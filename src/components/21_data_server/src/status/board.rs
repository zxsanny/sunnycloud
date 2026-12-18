//! [`MainStatusBoard`]: whole-site status on the main server (AZ-4520 AC-1, AC-3, AC-5, AC-7). Each data server's last
//! report, with two alarms the main server judges itself: `NoContact` when the data server has not called for longer
//! than the limit (a silent machine cannot report its own failure), and `ReleaseDiffers` when it runs another
//! release. The `NoContact` a data server reports of its own side is replaced by the main server's view. The board
//! is also the Health tab's data server item, which never touches readiness (AC-5).

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    ActiveAlarm, Actor, AlarmCode, CopyStatusItem, DataServerStatusBoard, StatusBoardError,
    async_trait,
};
use sc_clock::{Clock, Timestamp};
use sc_db::Db;
use sc_observability::{CheckFuture, HealthContributor, HealthItem, HealthStatus, log_error};
use uuid::Uuid;

use super::board_repo::{self, SiteRow, StoredReport};
use crate::{admin, fault};

/// The most alarms one report may carry: there are fewer codes than this.
const MAX_ALARMS: usize = 32;
const MAX_RELEASE: usize = 64;

pub struct MainStatusBoard {
    db: Db,
    clock: Arc<dyn Clock>,
    /// The release this main server runs.
    release: String,
    /// A data server silent for longer than this raises `NoContact`.
    contact_limit: Duration,
}

impl MainStatusBoard {
    pub fn new(db: Db, clock: Arc<dyn Clock>, release: String, contact_limit: Duration) -> Self {
        MainStatusBoard {
            db,
            clock,
            release,
            contact_limit,
        }
    }

    /// Every enrolled data server's status, without the administrator check: the Health tab's item.
    pub async fn status(&self) -> Result<Vec<CopyStatusItem>, StatusBoardError> {
        let rows = board_repo::site(&self.db).await.map_err(|error| {
            unexpected(fault::caused("data server status not read", None, error))
        })?;
        let now = self.clock.now_utc();
        Ok(rows.into_iter().map(|row| self.item(row, now)).collect())
    }

    fn item(&self, row: SiteRow, now: Timestamp) -> CopyStatusItem {
        let mut item = CopyStatusItem {
            data_server_id: row.id,
            files_missing: None,
            bytes_missing: None,
            waiting_for_key: None,
            database_lag_seconds: None,
            space_used: None,
            space_limit: None,
            last_contact_at: row.contacted.then_some(row.contact_or_enrolment),
            as_of: None,
            release: None,
            alarms: Vec::new(),
        };
        if let Some(report) = row.report {
            let [files, bytes, waiting, lag, used, limit] =
                report.figures.map(|figure| figure.map(unsigned));
            (item.files_missing, item.bytes_missing, item.waiting_for_key) =
                (files, bytes, waiting);
            (item.database_lag_seconds, item.space_used, item.space_limit) = (lag, used, limit);
            item.as_of = report.as_of;
            if let Some(release) = report.release.as_deref()
                && release != self.release
            {
                item.alarms.push(ActiveAlarm {
                    code: AlarmCode::ReleaseDiffers,
                    // Kept since the first report that differed; the main server's own upgrade starts it at the
                    // next report.
                    since: report.release_differs_since.unwrap_or(report.reported_at),
                    count: 1,
                });
            }
            item.release = report.release.clone();
            item.alarms.extend(reported_alarms(&report));
        }
        let silent_since = row.contact_or_enrolment.checked_add(self.contact_limit);
        if let Some(silent_since) = silent_since
            && now > silent_since
        {
            item.alarms.push(ActiveAlarm {
                code: AlarmCode::NoContact,
                since: silent_since,
                count: 1,
            });
        }
        item.alarms.sort_by_key(|alarm| alarm.code);
        item
    }
}

#[async_trait]
impl DataServerStatusBoard for MainStatusBoard {
    async fn report(
        &self,
        data_server_id: Uuid,
        report: &CopyStatusItem,
    ) -> Result<(), StatusBoardError> {
        let stored = stored(report, self.clock.now_utc()).ok_or(StatusBoardError::Invalid)?;
        let kept = board_repo::report(&self.db, data_server_id, &stored, &self.release)
            .await
            .map_err(|error| {
                unexpected(fault::caused(
                    "data server status not kept",
                    Some(data_server_id),
                    error,
                ))
            })?;
        // The token named an enrolled data server a moment ago; a revoke in between leaves nothing to keep.
        if kept {
            Ok(())
        } else {
            Err(StatusBoardError::Forbidden)
        }
    }

    async fn site(&self, actor: &Actor) -> Result<Vec<CopyStatusItem>, StatusBoardError> {
        if !admin::may_administer(actor) {
            return Err(StatusBoardError::Forbidden);
        }
        self.status().await
    }
}

/// The Health tab's item: `Degraded` while any data server has an alarm, naming ids and codes only.
pub struct DataServerHealth(pub Arc<MainStatusBoard>);

impl HealthContributor for DataServerHealth {
    fn name(&self) -> &str {
        "data_servers"
    }

    fn check(&self) -> CheckFuture<'_, HealthItem> {
        Box::pin(async move {
            match self.0.status().await {
                Ok(items) => health(&items),
                Err(error) => {
                    log_error!("data server status not read", err = &error);
                    HealthItem::new(HealthStatus::Down, "status not read")
                }
            }
        })
    }
}

fn health(items: &[CopyStatusItem]) -> HealthItem {
    let alarmed: Vec<String> = items
        .iter()
        .filter(|item| !item.alarms.is_empty())
        .map(|item| {
            let codes: Vec<&str> = item.alarms.iter().map(|alarm| alarm.code.name()).collect();
            format!("{}: {}", item.data_server_id, codes.join(", "))
        })
        .collect();
    if alarmed.is_empty() {
        HealthItem::ok()
    } else {
        HealthItem::new(HealthStatus::Degraded, alarmed.join("; "))
    }
}

/// The report's alarms the board keeps: all but its own view of contact, and codes this release knows.
fn reported_alarms(report: &StoredReport) -> Vec<ActiveAlarm> {
    report
        .codes
        .iter()
        .zip(&report.since)
        .zip(&report.counts)
        .filter_map(|((code, since), count)| {
            let code = AlarmCode::from_name(code)?;
            (code != AlarmCode::NoContact && code != AlarmCode::ReleaseDiffers).then(|| {
                ActiveAlarm {
                    code,
                    since: Timestamp::from_unix_micros(*since),
                    count: unsigned(*count),
                }
            })
        })
        .collect()
}

/// The report as stored, received at `now`; `None` when a value does not fit.
fn stored(report: &CopyStatusItem, now: Timestamp) -> Option<StoredReport> {
    let figures = [
        report.files_missing,
        report.bytes_missing,
        report.waiting_for_key,
        report.database_lag_seconds,
        report.space_used,
        report.space_limit,
    ];
    let mut converted = [None; 6];
    for (slot, figure) in converted.iter_mut().zip(figures) {
        *slot = figure.map(i64::try_from).transpose().ok()?;
    }
    let release = report.release.clone();
    if report.alarms.len() > MAX_ALARMS
        || release
            .as_ref()
            .is_some_and(|release| release.is_empty() || release.len() > MAX_RELEASE)
    {
        return None;
    }
    let counts = report
        .alarms
        .iter()
        .map(|alarm| i64::try_from(alarm.count).ok())
        .collect::<Option<Vec<i64>>>()?;
    Some(StoredReport {
        reported_at: now,
        as_of: report.as_of,
        figures: converted,
        release,
        release_differs_since: None,
        codes: report
            .alarms
            .iter()
            .map(|alarm| alarm.code.name().to_owned())
            .collect(),
        since: report
            .alarms
            .iter()
            .map(|alarm| alarm.since.as_unix_micros())
            .collect(),
        counts,
    })
}

/// A stored count; the check constraint and `stored` keep it from being negative.
fn unsigned(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn unexpected(fault: contracts::Fault) -> StatusBoardError {
    StatusBoardError::Unexpected(fault)
}
