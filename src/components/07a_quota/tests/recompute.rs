//! AC-1, AC-2 and AC-74 of the quota recompute: drift of both counters against the supplied truth, reported
//! without change or repaired on request. The log half of AC-1 is in `recompute_log.rs`.

use crate::support;

use contracts::{Drift, QuotaAdmin, QuotaAdminError};
use sc_db::DbError;
use sqlx::Connection;
use support::{GIB, Harness, MIB, admin, initialized, quota_row};
use uuid::Uuid;

const LIVE: i64 = 600 * MIB;
const OPEN: i64 = 40 * MIB;

/// `drift_of_both_columns_is_reported_separately_and_the_row_is_unchanged`,
/// `repair_sets_the_supplied_values_and_the_recheck_reports_no_drift`,
/// `equal_values_report_no_drift_and_a_difference_in_either_column_alone_is_drift`,
/// `repair_changes_only_the_named_account` and `an_account_without_a_row_is_not_found_with_or_without_repair`:
/// every case has accounts of its own on one database, so no case sees another's rows.
#[tokio::test]
async fn recompute_reports_drift_repairs_only_the_named_account_and_refuses_an_unknown_one() {
    // Arrange
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let quota = admin(&harness.api, GIB);
    let reported = Uuid::new_v4();
    initialized(&harness, GIB, reported, Some(2 * GIB), LIVE + 777, OPEN - 5).await;
    let repaired_id = Uuid::new_v4();
    initialized(
        &harness,
        GIB,
        repaired_id,
        Some(2 * GIB),
        LIVE + 777,
        OPEN - 5,
    )
    .await;
    let (equal, used_only, reserved_only) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    for id in [equal, used_only, reserved_only] {
        initialized(&harness, GIB, id, None, LIVE, OPEN).await;
    }
    let (target, other) = (Uuid::new_v4(), Uuid::new_v4());
    initialized(&harness, GIB, target, None, 1, 2).await;
    initialized(&harness, GIB, other, Some(GIB), 3, 4).await;
    let unknown = Uuid::new_v4();

    // Act
    let drift = quota
        .recompute_columns(reported, LIVE, OPEN, false)
        .await
        .unwrap();
    let through_port = QuotaAdmin::recompute(&quota, reported, LIVE, OPEN, false)
        .await
        .unwrap();
    let reported_row = quota_row(&mut conn, reported).await;
    let repaired = quota
        .recompute_columns(repaired_id, LIVE, OPEN, true)
        .await
        .unwrap();
    let after_repair = quota_row(&mut conn, repaired_id).await;
    let recheck = quota
        .recompute_columns(repaired_id, LIVE, OPEN, false)
        .await
        .unwrap();
    let none = quota
        .recompute_columns(equal, LIVE, OPEN, false)
        .await
        .unwrap();
    let used = quota
        .recompute_columns(used_only, LIVE - 1, OPEN, false)
        .await
        .unwrap();
    let reserved = quota
        .recompute_columns(reserved_only, LIVE, OPEN + 1, false)
        .await
        .unwrap();
    quota.recompute_columns(target, 10, 20, true).await.unwrap();
    let report = QuotaAdmin::recompute(&quota, unknown, 1, 1, false).await;
    let repair = QuotaAdmin::recompute(&quota, unknown, 1, 1, true).await;

    // Assert
    assert_eq!(
        drift.used,
        Drift {
            stored: LIVE + 777,
            computed: LIVE
        },
        "drift: used"
    );
    assert_eq!(
        drift.reserved,
        Drift {
            stored: OPEN - 5,
            computed: OPEN
        },
        "drift: reserved"
    );
    assert!(drift.found(), "drift is found");
    assert_eq!(through_port, drift.used, "drift: through the port");
    assert_eq!(
        reported_row,
        (Some(2 * GIB), LIVE + 777, OPEN - 5),
        "a report leaves the row unchanged"
    );

    assert!(repaired.found(), "repair: drift is found");
    assert_eq!(repaired.used.stored, LIVE + 777, "repair: used");
    assert_eq!(repaired.reserved.stored, OPEN - 5, "repair: reserved");
    assert_eq!(
        after_repair,
        (Some(2 * GIB), LIVE, OPEN),
        "repair sets the supplied values"
    );
    assert!(!recheck.found(), "the recheck reports no drift");
    assert_eq!(
        recheck.used,
        Drift {
            stored: LIVE,
            computed: LIVE
        },
        "recheck: used"
    );
    assert_eq!(
        recheck.reserved,
        Drift {
            stored: OPEN,
            computed: OPEN
        },
        "recheck: reserved"
    );

    assert!(!none.found(), "equal values report no drift");
    assert!(used.found(), "a difference in used alone is drift");
    assert_eq!(
        used.used,
        Drift {
            stored: LIVE,
            computed: LIVE - 1
        },
        "used only"
    );
    assert_eq!(
        used.reserved.stored, used.reserved.computed,
        "used only: reserved is equal"
    );
    assert!(reserved.found(), "a difference in reserved alone is drift");
    assert_eq!(
        reserved.reserved,
        Drift {
            stored: OPEN,
            computed: OPEN + 1
        },
        "reserved only"
    );
    assert_eq!(
        reserved.used.stored, reserved.used.computed,
        "reserved only: used is equal"
    );
    for id in [equal, used_only, reserved_only] {
        assert_eq!(
            quota_row(&mut conn, id).await,
            (None, LIVE, OPEN),
            "a report never changes a row"
        );
    }

    assert_eq!(
        quota_row(&mut conn, target).await,
        (None, 10, 20),
        "repair: the named account"
    );
    assert_eq!(
        quota_row(&mut conn, other).await,
        (Some(GIB), 3, 4),
        "repair: another account is untouched"
    );

    assert!(
        matches!(report, Err(QuotaAdminError::NotFound)),
        "an unknown account, report: {report:?}"
    );
    assert!(
        matches!(repair, Err(QuotaAdminError::NotFound)),
        "an unknown account, repair: {repair:?}"
    );
    conn.close().await.expect("close fixture connection");
    harness.finish().await;
}

#[tokio::test]
async fn a_failing_table_is_the_unexpected_tier_with_the_database_failure_as_source() {
    // Arrange
    let harness = Harness::new().await;
    let quota = admin(&harness.api, GIB);
    harness.db.admin_exec("DROP TABLE quota").await;

    // Act
    let result = QuotaAdmin::recompute(&quota, Uuid::new_v4(), 1, 1, true).await;

    // Assert
    let Err(QuotaAdminError::Unexpected(source)) = result else {
        panic!("expected the unexpected tier, got {result:?}");
    };
    assert!(source.downcast_ref::<DbError>().is_some());
    let message = QuotaAdminError::Unexpected(source).to_string();
    assert!(
        !message.contains("quota") && !message.contains("SQLSTATE"),
        "{message}"
    );
    harness.finish().await;
}
