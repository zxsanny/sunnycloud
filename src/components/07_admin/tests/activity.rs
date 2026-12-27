//! AZ-4845: the activity log for administrators over real audit rows and real accounts on PostgreSQL.

use crate::support;

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use contracts::{
    ActivityEntry, ActivityKind, ActivityLog, ActivityQuery, Actor, AdminError, Principal,
    PrincipalKind, Role,
};
use sc_audit::{AuditDetail, AuditEvent, AuditEventKind, AuditReader, AuditWriter, SubjectRef};
use sc_clock::{Clock, ManualClock};
use sc_testdb::{MIGRATOR, TestDb};
use sunnycloud_admin::ActivityLogImpl;
use sunnycloud_identity::IdentityAccounts;
use support::harness::START;
use support::seed::account;
use uuid::Uuid;

const ALICE: Uuid = Uuid::from_u128(0xa1);
const BORIS: Uuid = Uuid::from_u128(0xb0);
const TEAM: Uuid = Uuid::from_u128(0x7e);
/// Recorded, and gone from the accounts since.
const GONE: Uuid = Uuid::from_u128(0xdead);
const NODE: Uuid = Uuid::from_u128(0xf11e);
const PAGE: usize = 100;

struct Log {
    db: TestDb,
    clock: Arc<ManualClock>,
    writer: AuditWriter,
    activity: ActivityLogImpl,
}

impl Log {
    async fn new() -> Log {
        let db = TestDb::clone_template().await;
        let mut conn = db.conn_as(MIGRATOR).await;
        for (id, name, role) in [
            (ALICE, "Alice", "admin"),
            (BORIS, "Boris", "user"),
            (TEAM, "Family", "user"),
        ] {
            account(&mut conn, id, name, role, "active", START.as_unix_micros()).await;
        }
        let clock = sc_testdb::clock_at_start();
        let api = db.api().await;
        let dyn_clock: Arc<dyn Clock> = clock.clone();
        Log {
            writer: AuditWriter::new(api.clone(), dyn_clock.clone()),
            activity: ActivityLogImpl::new(
                AuditReader::new(api.clone()),
                Arc::new(IdentityAccounts::new(api, dyn_clock)),
            ),
            db,
            clock,
        }
    }

    async fn write(&self, event: AuditEvent) {
        self.writer.record(event).await.expect("recorded");
    }

    async fn read(&self, query: ActivityQuery) -> Vec<ActivityEntry> {
        self.activity
            .page(&caller(PrincipalKind::Session, Role::Admin), query)
            .await
            .expect("a page")
            .items
    }

    async fn finish(self) {
        let Log {
            db,
            clock,
            writer,
            activity,
        } = self;
        drop((clock, writer, activity));
        db.drop_db().await;
    }
}

fn caller(kind: PrincipalKind, role: Role) -> Actor {
    Actor::Admin(Principal {
        account_id: ALICE,
        kind,
        session_or_device_id: Uuid::from_u128(1),
        role,
        label: String::new(),
    })
}

fn event(
    kind: AuditEventKind,
    actor: Option<Uuid>,
    subject: Option<(&'static str, Uuid)>,
    detail: AuditDetail,
) -> AuditEvent {
    AuditEvent {
        actor_account_id: actor,
        subject: subject.map(|(subject_type, id)| SubjectRef { subject_type, id }),
        ip: Some(IpAddr::from([203, 0, 113, 7])),
        detail,
        ..AuditEvent::new(kind)
    }
}

/// Who, about whom, which member: their names, `?` for one that is gone.
fn names(entry: &ActivityEntry) -> [Option<&str>; 3] {
    [&entry.by, &entry.about, &entry.member].map(|party| {
        party
            .as_ref()
            .map(|party| party.name.as_deref().unwrap_or("?"))
    })
}

fn kinds(entries: &[ActivityEntry]) -> Vec<&'static str> {
    entries.iter().map(|entry| entry.event).collect()
}

#[tokio::test]
async fn only_an_admin_session_reads_it() {
    // Arrange
    let log = Log::new().await;

    for (kind, role) in [
        (PrincipalKind::Session, Role::User),
        (PrincipalKind::Device, Role::Admin),
    ] {
        // Act
        let answer = log
            .activity
            .page(&caller(kind, role), ActivityQuery::default())
            .await;

        // Assert
        assert!(matches!(answer, Err(AdminError::Forbidden)), "{answer:?}");
    }
    log.finish().await;
}

#[tokio::test]
async fn an_entry_names_the_people_and_never_says_which_file_or_link() {
    // Arrange
    let log = Log::new().await;
    let link = ("share_link", Uuid::from_u128(0x11));
    let share = |member| {
        AuditDetail::new()
            .with_id("node_id", NODE)
            .with_id("member_id", member)
            .with_code("role", "editor")
    };
    // Boris leaves a share: named twice, unlike somebody who removes a public link.
    log.write(event(
        AuditEventKind::ShareRevoked,
        Some(BORIS),
        Some(("user_share", Uuid::from_u128(0x12))),
        share(BORIS),
    ))
    .await;
    log.write(event(
        AuditEventKind::ShareCreated,
        Some(ALICE),
        Some(("user_share", Uuid::from_u128(0x12))),
        share(BORIS),
    ))
    .await;
    let visit = AuditDetail::new()
        .with_id("account_id", BORIS)
        .with_id("node_id", NODE);
    log.write(event(
        AuditEventKind::ShareAccessed,
        None,
        Some(link),
        visit,
    ))
    .await;
    let team = AuditDetail::new()
        .with_code("action", "team_member_set")
        .with_id("member_id", BORIS);
    log.write(event(
        AuditEventKind::AdminAction,
        Some(ALICE),
        Some(("account", TEAM)),
        team,
    ))
    .await;
    log.write(event(
        AuditEventKind::AccountDeleted,
        None,
        Some(("account", GONE)),
        AuditDetail::new(),
    ))
    .await;
    let limit = AuditDetail::new()
        .with_code("limit", "share_password")
        .with_code("not_for_admins", "x");
    log.write(event(AuditEventKind::AbuseTrip, None, Some(link), limit))
        .await;

    // Act
    let entries = log.read(ActivityQuery::default()).await;

    // Assert
    assert_eq!(
        entries.iter().map(names).collect::<Vec<_>>(),
        [
            [None, None, None],
            [None, Some("?"), None],
            [Some("Alice"), Some("Family"), Some("Boris")],
            [None, Some("Boris"), None],
            [Some("Alice"), Some("Boris"), None],
            [Some("Boris"), Some("Boris"), None],
        ]
    );
    let code = |key: &str, code: &str| vec![(key.to_owned(), code.to_owned())];
    assert_eq!(entries[4].codes, code("role", "editor"));
    assert_eq!(entries[0].codes, code("limit", "share_password"));
    let addresses: Vec<bool> = entries
        .iter()
        .map(|entry| entry.address.is_some())
        .collect();
    assert_eq!(addresses, [true, false, false, false, false, false]);
    let everything = format!("{entries:?}");
    for hidden in [NODE, link.1] {
        assert!(!everything.contains(&hidden.to_string()), "{everything}");
    }
    log.finish().await;
}

#[tokio::test]
async fn the_filters_narrow_it_and_routine_checks_and_vault_failures_stay_out() {
    // Arrange
    let log = Log::new().await;
    let about = |id| Some(("account", id));
    let member = AuditDetail::new().with_id("member_id", BORIS);
    let none = AuditDetail::new;
    for (kind, actor, subject, detail) in [
        (AuditEventKind::ScrubSummary, None, None, none()),
        (AuditEventKind::VaultFailure, Some(BORIS), None, none()),
        (AuditEventKind::SignIn, Some(ALICE), None, none()),
        (AuditEventKind::ShareCreated, Some(ALICE), None, member),
    ] {
        log.write(event(kind, actor, subject, detail)).await;
    }
    log.clock.tick(Duration::from_secs(3600));
    let noon = log.clock.now_utc();
    log.write(event(
        AuditEventKind::AdminAction,
        Some(ALICE),
        about(BORIS),
        none(),
    ))
    .await;
    log.write(event(AuditEventKind::BlobRepaired, None, None, none()))
        .await;
    let query = ActivityQuery::default();
    let of = |kind| ActivityQuery {
        kind: Some(kind),
        ..query
    };

    // Act and assert
    assert_eq!(
        kinds(&log.read(query).await),
        ["blob_repaired", "admin_action", "share_created", "sign_in"]
    );
    for (kind, expected) in [
        (ActivityKind::Security, "sign_in"),
        (ActivityKind::Sharing, "share_created"),
        (ActivityKind::Admin, "admin_action"),
        (ActivityKind::Server, "blob_repaired"),
    ] {
        assert_eq!(kinds(&log.read(of(kind)).await), [expected], "{kind:?}");
    }
    let boris = ActivityQuery {
        person: Some(BORIS),
        ..query
    };
    assert_eq!(
        kinds(&log.read(boris).await),
        ["admin_action", "share_created"]
    );
    let since = ActivityQuery {
        from: Some(noon),
        ..query
    };
    let until = ActivityQuery {
        to: Some(noon),
        ..query
    };
    assert_eq!(
        kinds(&log.read(since).await),
        ["blob_repaired", "admin_action"]
    );
    assert_eq!(kinds(&log.read(until).await), ["share_created", "sign_in"]);
    log.finish().await;
}

#[tokio::test]
async fn the_pages_repeat_and_miss_nothing_while_new_entries_arrive() {
    // Arrange
    let log = Log::new().await;
    let sign_in = || {
        event(
            AuditEventKind::SignIn,
            Some(BORIS),
            None,
            AuditDetail::new(),
        )
    };
    for _ in 0..PAGE + 1 {
        log.write(sign_in()).await;
    }
    let admin = caller(PrincipalKind::Session, Role::Admin);

    // Act
    let first = log.activity.page(&admin, ActivityQuery::default()).await;
    let first = first.expect("first page");
    log.write(sign_in()).await;
    let second = ActivityQuery {
        before: first.next,
        ..ActivityQuery::default()
    };
    let second = log
        .activity
        .page(&admin, second)
        .await
        .expect("second page");

    // Assert
    assert_eq!(first.items.len(), PAGE);
    assert_eq!(second.items.len(), 1);
    assert_eq!(second.next, None);
    let ids: Vec<i64> = first
        .items
        .iter()
        .chain(&second.items)
        .map(|entry| entry.id)
        .collect();
    assert!(ids.windows(2).all(|pair| pair[0] == pair[1] + 1), "{ids:?}");
    log.finish().await;
}
