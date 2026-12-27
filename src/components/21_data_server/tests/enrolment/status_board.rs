//! AZ-4520 on the main server, on a real PostgreSQL 18: each data server's last report listed by its id with exact
//! figures, none with no data server (AC-1); the main server's own alarms, no contact and another release, raised and
//! cleared (AC-3); the Health tab's item (AC-5); administrators only (AC-7).

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    ActiveAlarm, Actor, AlarmCode, CopyStatusItem, DataServerStatusBoard, Principal, PrincipalKind,
    RECIPIENT_PUBLIC_KEY_LEN, Role, StatusBoardError,
};
use sc_clock::{Clock, ManualClock, Timestamp};
use sc_observability::{HealthContributor, HealthStatus};
use sunnycloud_data_server::{DataServerHealth, MainStatusBoard};
use uuid::Uuid;

use crate::enrolment::support::{Env, contact};

/// 2026-11-05T12:00:00Z, when the fixture rows were enrolled.
const ENROLLED: Timestamp = Timestamp::from_unix_micros(1_793_880_000_000_000);
const LIMIT: Duration = Duration::from_secs(600);

fn board(env: &Env, clock: &Arc<ManualClock>) -> MainStatusBoard {
    MainStatusBoard::new(env.api.clone(), clock.clone(), "1.4.0".to_owned(), LIMIT)
}

fn clock(after_enrolment: Duration) -> Arc<ManualClock> {
    Arc::new(ManualClock::new(
        ENROLLED.checked_add(after_enrolment).expect("time"),
    ))
}

fn report(
    id: Uuid,
    files: u64,
    bytes: u64,
    release: &str,
    alarms: Vec<ActiveAlarm>,
) -> CopyStatusItem {
    CopyStatusItem {
        data_server_id: id,
        files_missing: Some(files),
        bytes_missing: Some(bytes),
        waiting_for_key: Some(1),
        database_lag_seconds: Some(3),
        space_used: Some(4_000),
        space_limit: None,
        last_contact_at: None,
        as_of: Some(ENROLLED),
        release: Some(release.to_owned()),
        alarms,
    }
}

fn user() -> Actor {
    Actor::Admin(Principal {
        account_id: Uuid::new_v4(),
        kind: PrincipalKind::Session,
        session_or_device_id: Uuid::new_v4(),
        role: Role::User,
        label: String::new(),
    })
}

fn codes(item: &CopyStatusItem) -> Vec<AlarmCode> {
    item.alarms.iter().map(|alarm| alarm.code).collect()
}

#[tokio::test]
async fn each_data_server_is_listed_by_its_id_with_the_figures_it_reported() {
    // Arrange
    let env = Env::new().await;
    let clock = clock(Duration::from_secs(60));
    let board = board(&env, &clock);
    let none = board.site(&Actor::Operator).await.expect("empty site");
    let one = env
        .data_server_row("enrolled", &[1; RECIPIENT_PUBLIC_KEY_LEN], &[])
        .await;
    let two = env
        .data_server_row("enrolled", &[2; RECIPIENT_PUBLIC_KEY_LEN], &[])
        .await;
    let revoked = env
        .data_server_row("revoked", &[3; RECIPIENT_PUBLIC_KEY_LEN], &[])
        .await;
    let damaged = ActiveAlarm {
        code: AlarmCode::DamagedCopy,
        since: ENROLLED,
        count: 2,
    };

    // Act
    board
        .report(one, &report(Uuid::nil(), 5, 50_000, "1.4.0", vec![damaged]))
        .await
        .expect("one");
    board
        .report(two, &report(Uuid::nil(), 0, 0, "1.4.0", Vec::new()))
        .await
        .expect("two");
    let refused = board
        .report(revoked, &report(revoked, 0, 0, "1.4.0", Vec::new()))
        .await;
    let site = board.site(&Actor::Operator).await.expect("site");

    // Assert
    assert!(none.is_empty());
    assert!(matches!(refused, Err(StatusBoardError::Forbidden)));
    let ids: Vec<Uuid> = site.iter().map(|item| item.data_server_id).collect();
    assert_eq!(ids.len(), 2);
    let first = site
        .iter()
        .find(|item| item.data_server_id == one)
        .expect("one listed");
    let second = site
        .iter()
        .find(|item| item.data_server_id == two)
        .expect("two listed");
    assert_eq!(
        (
            first.files_missing,
            first.bytes_missing,
            first.waiting_for_key,
            first.database_lag_seconds
        ),
        (Some(5), Some(50_000), Some(1), Some(3))
    );
    assert_eq!(
        (first.space_used, first.space_limit, first.as_of),
        (Some(4_000), None, Some(ENROLLED))
    );
    assert_eq!(first.alarms, [damaged]);
    assert_eq!((second.files_missing, second.alarms.len()), (Some(0), 0));
    drop(board);
    env.finish().await;
}

#[tokio::test]
async fn silence_and_another_release_raise_the_main_servers_alarms_and_clear() {
    // Arrange
    let env = Env::new().await;
    let clock = clock(Duration::from_secs(60));
    let board = board(&env, &clock);
    let id = env
        .data_server_row("enrolled", &[1; RECIPIENT_PUBLIC_KEY_LEN], &[])
        .await;
    let never_reported = board.status().await.expect("before a report");

    // Act
    clock.tick(LIMIT);
    let silent = board.status().await.expect("silent");
    board
        .report(id, &report(id, 0, 0, "1.3.9", Vec::new()))
        .await
        .expect("old release");
    let differs_from = clock.now_utc();
    clock.tick(Duration::from_secs(60));
    board
        .report(id, &report(id, 0, 0, "1.3.9", Vec::new()))
        .await
        .expect("still old");
    contact(&env, id, clock.now_utc()).await;
    let other_release = board.status().await.expect("other release");
    board
        .report(id, &report(id, 0, 0, "1.4.0", Vec::new()))
        .await
        .expect("upgraded");
    let cleared = board.status().await.expect("cleared");

    // Assert
    assert!(
        never_reported[0].alarms.is_empty(),
        "within the limit of its enrolment"
    );
    assert_eq!(never_reported[0].files_missing, None);
    assert_eq!(codes(&silent[0]), [AlarmCode::NoContact]);
    assert_eq!(
        silent[0].alarms[0].since,
        ENROLLED.checked_add(LIMIT).expect("time")
    );
    assert_eq!(codes(&other_release[0]), [AlarmCode::ReleaseDiffers]);
    assert_eq!(
        other_release[0].alarms[0].since, differs_from,
        "kept from the first report that differed"
    );
    assert!(cleared[0].alarms.is_empty(), "{:?}", cleared[0].alarms);
    drop(board);
    env.finish().await;
}

#[tokio::test]
async fn a_report_of_no_contact_from_the_data_server_side_is_replaced_by_the_main_servers_view() {
    // Arrange
    let env = Env::new().await;
    let clock = clock(Duration::from_secs(60));
    let board = board(&env, &clock);
    let id = env
        .data_server_row("enrolled", &[1; RECIPIENT_PUBLIC_KEY_LEN], &[])
        .await;
    let stale = ActiveAlarm {
        code: AlarmCode::NoContact,
        since: ENROLLED,
        count: 1,
    };

    // Act
    board
        .report(id, &report(id, 0, 0, "1.4.0", vec![stale]))
        .await
        .expect("report");
    let site = board.status().await.expect("status");

    // Assert
    assert!(site[0].alarms.is_empty());
    drop(board);
    env.finish().await;
}

/// AC-5: an alarm shows on the Health tab as degraded with ids and codes only.
#[tokio::test]
async fn the_health_item_is_degraded_while_any_data_server_has_an_alarm() {
    // Arrange
    let env = Env::new().await;
    let clock = clock(Duration::from_secs(60));
    let board = Arc::new(board(&env, &clock));
    let health = DataServerHealth(board.clone());
    let quiet = health.check().await;
    let id = env
        .data_server_row("enrolled", &[1; RECIPIENT_PUBLIC_KEY_LEN], &[])
        .await;

    // Act
    clock.tick(LIMIT);
    let alarmed = health.check().await;

    // Assert
    assert_eq!(quiet.status, HealthStatus::Ok);
    assert_eq!(alarmed.status, HealthStatus::Degraded);
    assert_eq!(alarmed.detail, format!("{id}: no_contact"));
    drop((health, board));
    env.finish().await;
}

#[tokio::test]
async fn a_user_is_refused_and_a_report_that_does_not_fit_is_invalid() {
    // Arrange
    let env = Env::new().await;
    let clock = clock(Duration::from_secs(60));
    let board = board(&env, &clock);
    let id = env
        .data_server_row("enrolled", &[1; RECIPIENT_PUBLIC_KEY_LEN], &[])
        .await;
    let mut too_big = report(id, 0, 0, "1.4.0", Vec::new());
    too_big.bytes_missing = Some(u64::MAX);

    // Act
    let listed = board.site(&user()).await;
    let invalid = board.report(id, &too_big).await;

    // Assert
    assert!(matches!(listed, Err(StatusBoardError::Forbidden)));
    assert!(matches!(invalid, Err(StatusBoardError::Invalid)));
    drop(board);
    env.finish().await;
}
