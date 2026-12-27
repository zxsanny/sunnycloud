//! AZ-4735: an administrator sets, lists and removes the space limit of a server; nobody else can.

use crate::support;

use contracts::{Actor, AdminError, AdminService, PrincipalKind, Role, SpaceLimit};
use support::harness::{Harness, admin_actor, principal};
use support::seed;
use support::space_limits_double::{DATA_SERVER, MAIN_DISK};
use uuid::Uuid;

const TB: i64 = 1_000_000_000_000;

#[tokio::test]
async fn each_server_has_its_own_limit_and_every_change_is_audited() {
    // Arrange
    let harness = Harness::new().await;
    let admin = Uuid::new_v4();
    let mut conn = harness.fixture().await;
    seed::admin(&mut conn, admin).await;
    let caller = admin_actor(admin);
    let service: &dyn AdminService = &harness.service;

    // Act
    let main = service.set_space_limit(&caller, None, Some(TB)).await;
    let data = service
        .set_space_limit(&caller, Some(DATA_SERVER), Some(2 * TB))
        .await;
    let both = service.space_limits(&caller).await.expect("limits");
    let removed = service.set_space_limit(&caller, None, None).await;
    let left = service.space_limits(&caller).await.expect("limits");
    let unknown = service
        .set_space_limit(&caller, Some(Uuid::new_v4()), Some(TB))
        .await;
    let negative = service.set_space_limit(&caller, None, Some(-1)).await;

    // Assert
    assert!(main.is_ok() && data.is_ok() && removed.is_ok());
    let limit = |data_server, limit_bytes| SpaceLimit {
        data_server,
        limit_bytes,
    };
    assert_eq!(both.main_disk_bytes, MAIN_DISK);
    assert_eq!(
        both.limits,
        [limit(None, TB), limit(Some(DATA_SERVER), 2 * TB)]
    );
    assert_eq!(left.limits, [limit(Some(DATA_SERVER), 2 * TB)]);
    assert!(matches!(unknown, Err(AdminError::NotFound)), "{unknown:?}");
    assert!(
        matches!(negative, Err(AdminError::InvalidLimit)),
        "{negative:?}"
    );
    let rows = seed::audit_rows(&mut conn).await;
    let audited: Vec<_> = rows
        .iter()
        .map(|row| (row.action.as_deref(), row.subject_id))
        .collect();
    assert_eq!(
        audited,
        [
            (Some("space_limit_set"), None),
            (Some("space_limit_set"), Some(DATA_SERVER)),
            (Some("space_limit_removed"), None),
        ]
    );
    drop(conn);
    harness.finish().await;
}

#[tokio::test]
async fn only_an_admin_session_reads_or_changes_the_limits() {
    // Arrange
    let harness = Harness::new().await;
    let service: &dyn AdminService = &harness.service;
    let id = Uuid::new_v4();

    for caller in [
        Actor::Admin(principal(id, PrincipalKind::Session, Role::User)),
        Actor::Admin(principal(id, PrincipalKind::Device, Role::Admin)),
    ] {
        // Act
        let read = service.space_limits(&caller).await;
        let write = service.set_space_limit(&caller, None, Some(1)).await;

        // Assert
        assert!(matches!(read, Err(AdminError::Forbidden)), "{read:?}");
        assert!(matches!(write, Err(AdminError::Forbidden)), "{write:?}");
    }
    harness.finish().await;
}
