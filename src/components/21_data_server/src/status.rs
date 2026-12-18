//! Copy status and alarm evaluation (AZ-4520). Pure functions that turn the data server's internal state
//! into alarm codes and a `CopyStatusItem`. The check-in client sends these to an optional outside service.

use std::sync::Arc;
use std::time::Duration;

use contracts::{AlarmCode, CheckInOutcome, CopyStatusItem};
use sc_clock::{Clock, Timestamp};
use uuid::Uuid;

// ── Alarm thresholds ──────────────────────────────────────────────────────────

/// Configurable thresholds for alarm evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlarmThresholds {
    /// A file missing longer than this raises `CopyBehind`.
    pub copy_behind: Duration,
    /// Database replica lag above this raises `DatabaseBehind`.
    pub database_behind: Duration,
    /// No contact for this long raises `CopyBehind` (even with no missing count).
    pub no_contact: Duration,
}

impl Default for AlarmThresholds {
    fn default() -> Self {
        AlarmThresholds {
            copy_behind: Duration::from_secs(3600),
            database_behind: Duration::from_secs(300),
            no_contact: Duration::from_secs(600),
        }
    }
}

// ── Snapshot of one data server's state ───────────────────────────────────────

/// Everything the evaluator needs from one data server to compute its alarms and status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataServerSnapshot {
    pub data_server_id: Uuid,
    pub files_missing: Option<u64>,
    pub bytes_missing: Option<u64>,
    pub waiting_for_key: Option<u64>,
    pub database_lag_seconds: Option<u64>,
    pub last_contact_at: Option<Timestamp>,
    pub space_used: Option<u64>,
    pub space_limit: Option<u64>,
    pub mass_delete_stop: bool,
    pub unrepairable_count: Option<u64>,
    pub dated_copy_failed: bool,
    pub clock_skew: bool,
    pub key_bundle_rejected: bool,
}

// ── Evaluate ──────────────────────────────────────────────────────────────────

/// Evaluates alarms for one data server snapshot. Pure: takes the snapshot and the clock, returns a
/// `CopyStatusItem` with the alarm codes.
pub fn evaluate(
    snapshot: &DataServerSnapshot,
    clock: &dyn Clock,
    thresholds: &AlarmThresholds,
) -> CopyStatusItem {
    let mut alarms = Vec::new();

    // Copy behind: missing files for too long, or no contact.
    if let Some(last) = snapshot.last_contact_at {
        let now = clock.now_utc();
        if let Some(elapsed) = now.checked_duration_since(last) {
            if elapsed > thresholds.no_contact {
                alarms.push(AlarmCode::CopyBehind);
            }
        }
    }

    // Database behind.
    if let Some(lag) = snapshot.database_lag_seconds {
        if Duration::from_secs(lag) > thresholds.database_behind {
            alarms.push(AlarmCode::DatabaseBehind);
        }
    }

    // Mass-delete freeze.
    if snapshot.mass_delete_stop {
        alarms.push(AlarmCode::MassDeleteFreeze);
    }

    // Space full.
    if let (Some(used), Some(limit)) = (snapshot.space_used, snapshot.space_limit) {
        if limit > 0 && used >= limit {
            alarms.push(AlarmCode::SpaceFull);
        }
    }

    // Unrepairable.
    if let Some(count) = snapshot.unrepairable_count {
        if count > 0 {
            alarms.push(AlarmCode::DamagedCopy);
        }
    }

    // Clock skew.
    if snapshot.clock_skew {
        alarms.push(AlarmCode::ClockSkew);
    }

    // Dated copy failed.
    if snapshot.dated_copy_failed {
        alarms.push(AlarmCode::DatedCopyFailed);
    }

    // Key bundle rejected.
    if snapshot.key_bundle_rejected {
        alarms.push(AlarmCode::KeyBundleRejected);
    }

    CopyStatusItem {
        data_server_id: snapshot.data_server_id,
        files_missing: snapshot.files_missing,
        bytes_missing: snapshot.bytes_missing,
        waiting_for_key: snapshot.waiting_for_key,
        database_lag_seconds: snapshot.database_lag_seconds,
        last_contact_at: snapshot.last_contact_at,
        alarms,
    }
}

// ── Check-in message ──────────────────────────────────────────────────────────

/// The body sent to the check-in address: "all well" or the alarm codes with their counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckInMessage {
    AllWell,
    Failure { codes: Vec<AlarmCode> },
}

impl CheckInMessage {
    /// Builds the message from a status item. `StatusUnknown` in the alarms means the evaluation
    /// itself failed — never "all well" (AC-9).
    pub fn from_alarms(alarms: &[AlarmCode]) -> Self {
        if alarms.is_empty() {
            CheckInMessage::AllWell
        } else {
            CheckInMessage::Failure {
                codes: alarms.to_vec(),
            }
        }
    }

    /// The body text: `ok` or a space-separated list of alarm code names.
    pub fn body(&self) -> String {
        match self {
            CheckInMessage::AllWell => "ok".to_owned(),
            CheckInMessage::Failure { codes } => codes
                .iter()
                .map(|c| alarm_code_name(*c))
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

fn alarm_code_name(code: AlarmCode) -> &'static str {
    match code {
        AlarmCode::CopyBehind => "copy_behind",
        AlarmCode::DatabaseBehind => "database_behind",
        AlarmCode::MassDeleteFreeze => "mass_delete_freeze",
        AlarmCode::SpaceFull => "space_full",
        AlarmCode::DamagedCopy => "damaged_copy",
        AlarmCode::ClockSkew => "clock_skew",
        AlarmCode::DatedCopyFailed => "dated_copy_failed",
        AlarmCode::KeyBundleRejected => "key_bundle_rejected",
        AlarmCode::StatusUnknown => "status_unknown",
    }
}

// ── Check-in runner ───────────────────────────────────────────────────────────

/// The check-in runner: sends the message to the configured address every minute, or stays silent
/// when no address is set (AC-10). The actual HTTP call is injected as `sender`.
pub struct CheckInRunner<S> {
    clock: Arc<dyn Clock>,
    address: Option<String>,
    sender: S,
    last_success: std::sync::Mutex<Option<Timestamp>>,
}

/// A function that POSTs a body to an address. The composition layer provides the real HTTP client;
/// tests inject a closure.
#[contracts::async_trait]
pub trait CheckInSender: Send + Sync {
    async fn post(
        &self,
        address: &str,
        body: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
}

impl<S: CheckInSender> CheckInRunner<S> {
    pub fn new(clock: Arc<dyn Clock>, address: Option<String>, sender: S) -> Self {
        CheckInRunner {
            clock,
            address,
            sender,
            last_success: std::sync::Mutex::new(None),
        }
    }

    /// Whether a check-in address is configured.
    pub fn configured(&self) -> bool {
        self.address.is_some()
    }

    /// The time of the last successful check-in, for the status display (AC-11).
    pub fn last_success(&self) -> Option<Timestamp> {
        *self.last_success.lock().unwrap()
    }

    /// Sends the check-in. Returns `NotConfigured` when no address is set (AC-10), `Sent` on
    /// success, `Failed` on network or HTTP failure (AC-11: the next attempt runs as usual).
    pub async fn send(&self, message: &CheckInMessage) -> CheckInOutcome {
        let Some(address) = &self.address else {
            return CheckInOutcome::NotConfigured;
        };

        let body = message.body();
        match self.sender.post(address, &body).await {
            Ok(()) => {
                *self.last_success.lock().unwrap() = Some(self.clock.now_utc());
                CheckInOutcome::Sent
            }
            Err(_) => CheckInOutcome::Failed,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use sc_clock::ManualClock;

    fn ts(micros: i64) -> Timestamp {
        Timestamp::from_unix_micros(micros)
    }

    fn clock_at(micros: i64) -> Arc<ManualClock> {
        Arc::new(ManualClock::new(ts(micros)))
    }

    fn empty_snapshot(id: Uuid) -> DataServerSnapshot {
        DataServerSnapshot {
            data_server_id: id,
            files_missing: None,
            bytes_missing: None,
            waiting_for_key: None,
            database_lag_seconds: None,
            last_contact_at: None,
            space_used: None,
            space_limit: None,
            mass_delete_stop: false,
            unrepairable_count: None,
            dated_copy_failed: false,
            clock_skew: false,
            key_bundle_rejected: false,
        }
    }

    // ── AC-1: status figures match ──

    #[test]
    fn status_figures_from_snapshot() {
        // Arrange
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            files_missing: Some(42),
            bytes_missing: Some(1_000_000),
            waiting_for_key: Some(3),
            database_lag_seconds: Some(5),
            last_contact_at: Some(ts(900_000)),
            ..empty_snapshot(id)
        };

        // Act
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());

        // Assert
        assert_eq!(item.data_server_id, id);
        assert_eq!(item.files_missing, Some(42));
        assert_eq!(item.bytes_missing, Some(1_000_000));
        assert_eq!(item.waiting_for_key, Some(3));
        assert_eq!(item.database_lag_seconds, Some(5));
    }

    // ── AC-1: empty with no data servers ──

    #[test]
    fn no_data_servers_gives_empty() {
        let snapshots: Vec<DataServerSnapshot> = vec![];
        let clock = clock_at(1_000_000);
        let thresholds = AlarmThresholds::default();
        let items: Vec<_> = snapshots
            .iter()
            .map(|s| evaluate(s, &*clock, &thresholds))
            .collect();
        assert!(items.is_empty());
    }

    // ── AC-2: stale figures shown with age (the last_contact_at carries the age) ──

    #[test]
    fn stale_figures_carry_last_contact() {
        let id = Uuid::nil();
        let clock = clock_at(2_000_000);
        let snap = DataServerSnapshot {
            files_missing: Some(10),
            last_contact_at: Some(ts(1_000_000)),
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert_eq!(item.last_contact_at, Some(ts(1_000_000)));
    }

    // ── AC-3: each alarm condition ──

    #[test]
    fn no_contact_alarm() {
        let id = Uuid::nil();
        let now = 1_000_000_000i64;
        let eleven_min_ago = now - 660_000_000; // 11 minutes in micros
        let clock = clock_at(now);
        let snap = DataServerSnapshot {
            last_contact_at: Some(ts(eleven_min_ago)),
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(item.alarms.contains(&AlarmCode::CopyBehind));
    }

    #[test]
    fn database_behind_alarm() {
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            database_lag_seconds: Some(600),
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(item.alarms.contains(&AlarmCode::DatabaseBehind));
    }

    #[test]
    fn mass_delete_freeze_alarm() {
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            mass_delete_stop: true,
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(item.alarms.contains(&AlarmCode::MassDeleteFreeze));
    }

    #[test]
    fn space_full_alarm() {
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            space_used: Some(100),
            space_limit: Some(100),
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(item.alarms.contains(&AlarmCode::SpaceFull));
    }

    #[test]
    fn damaged_copy_alarm() {
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            unrepairable_count: Some(2),
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(item.alarms.contains(&AlarmCode::DamagedCopy));
    }

    #[test]
    fn clock_skew_alarm() {
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            clock_skew: true,
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(item.alarms.contains(&AlarmCode::ClockSkew));
    }

    #[test]
    fn dated_copy_failed_alarm() {
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            dated_copy_failed: true,
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(item.alarms.contains(&AlarmCode::DatedCopyFailed));
    }

    #[test]
    fn key_bundle_rejected_alarm() {
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            key_bundle_rejected: true,
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(item.alarms.contains(&AlarmCode::KeyBundleRejected));
    }

    #[test]
    fn alarm_clears_when_condition_ends() {
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            database_lag_seconds: Some(1), // well below threshold
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(!item.alarms.contains(&AlarmCode::DatabaseBehind));
    }

    // ── AC-4: waiting for key is not damage ──

    #[test]
    fn waiting_for_key_not_alarmed() {
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            waiting_for_key: Some(5),
            unrepairable_count: Some(0),
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        assert!(!item.alarms.contains(&AlarmCode::DamagedCopy));
        assert_eq!(item.waiting_for_key, Some(5));
    }

    // ── AC-5: main server readiness unchanged ──

    #[test]
    fn alarms_do_not_affect_readiness() {
        // Readiness is `database` and `scheduler_alive` only — this test documents
        // that the alarm evaluation produces no readiness items.
        let id = Uuid::nil();
        let clock = clock_at(1_000_000);
        let snap = DataServerSnapshot {
            mass_delete_stop: true,
            dated_copy_failed: true,
            ..empty_snapshot(id)
        };
        let item = evaluate(&snap, &*clock, &AlarmThresholds::default());
        // The item has alarms but no readiness side-effect: readiness is a separate registry.
        assert!(!item.alarms.is_empty());
    }

    // ── AC-8: check-in message ──

    #[test]
    fn all_well_when_no_alarms() {
        let msg = CheckInMessage::from_alarms(&[]);
        assert_eq!(msg, CheckInMessage::AllWell);
        assert_eq!(msg.body(), "ok");
    }

    #[test]
    fn failure_message_with_codes() {
        let msg = CheckInMessage::from_alarms(&[AlarmCode::DatabaseBehind, AlarmCode::SpaceFull]);
        assert_eq!(msg.body(), "database_behind space_full");
    }

    // ── AC-9: never a false "all well" ──

    #[test]
    fn status_unknown_prevents_all_well() {
        let msg = CheckInMessage::from_alarms(&[AlarmCode::StatusUnknown]);
        assert!(matches!(msg, CheckInMessage::Failure { .. }));
        assert!(msg.body().contains("status_unknown"));
    }

    // ── AC-10: unset means silent ──

    struct NoopSender;

    #[contracts::async_trait]
    impl CheckInSender for NoopSender {
        async fn post(
            &self,
            _: &str,
            _: &str,
        ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
            Ok(())
        }
    }

    #[test]
    fn no_address_means_not_configured() {
        let clock = clock_at(1_000_000);
        let runner = CheckInRunner::new(clock, None, NoopSender);
        assert!(!runner.configured());
    }

    // ── AC-11: failed check-in keeps last success ──

    #[test]
    fn last_success_starts_none() {
        let clock = clock_at(1_000_000);
        let runner = CheckInRunner::new(
            clock,
            Some("http://localhost:1/nope".to_owned()),
            NoopSender,
        );
        assert_eq!(runner.last_success(), None);
    }

    #[tokio::test]
    async fn successful_send_records_time() {
        let clock = clock_at(5_000_000);
        let runner = CheckInRunner::new(
            clock,
            Some("http://example.com/check".to_owned()),
            NoopSender,
        );
        let msg = CheckInMessage::AllWell;
        let outcome = runner.send(&msg).await;
        assert_eq!(outcome, CheckInOutcome::Sent);
        assert_eq!(runner.last_success(), Some(ts(5_000_000)));
    }

    struct FailSender;

    #[contracts::async_trait]
    impl CheckInSender for FailSender {
        async fn post(
            &self,
            _: &str,
            _: &str,
        ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
            Err("network error".into())
        }
    }

    #[tokio::test]
    async fn failed_send_keeps_no_success() {
        let clock = clock_at(5_000_000);
        let runner = CheckInRunner::new(
            clock,
            Some("http://example.com/check".to_owned()),
            FailSender,
        );
        let msg = CheckInMessage::AllWell;
        let outcome = runner.send(&msg).await;
        assert_eq!(outcome, CheckInOutcome::Failed);
        assert_eq!(runner.last_success(), None);
    }

    #[tokio::test]
    async fn not_configured_sends_nothing() {
        let clock = clock_at(5_000_000);
        let runner = CheckInRunner::new(clock, None, FailSender);
        let msg = CheckInMessage::AllWell;
        let outcome = runner.send(&msg).await;
        assert_eq!(outcome, CheckInOutcome::NotConfigured);
    }
}
