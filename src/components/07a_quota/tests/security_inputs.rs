//! ST-07a-2 (AZ-3772 AC-2): hostile byte counts at the ledger boundary. One account has the limit 1 GiB; the other
//! has `i64::MAX`, which the harness writes as the schema owner because `set_limit` refuses a limit above 2^53. Each
//! gets `reserve(i64::MAX)`, `reserve(-1)`, `adjust_used(i64::MIN)` and, in one transaction, a granted reservation
//! followed by one that brings the sum one byte past `i64::MAX`. Every hostile call returns a typed error
//! (`QuotaExceeded` with the row's own values, or `InvariantViolation`), the row keeps exact, non-negative counters
//! within its limit, the CHECK constraint is still there and validated, and no error carries database text.
//!
//! The headroom `limit - used - reserved` of a row is negative once the limit drops under the usage (a lowered limit is
//! accepted, and `adjust_used` does not check the limit), and below `i64::MIN` when the usage is extreme: a reservation
//! granted under the largest limit, `adjust_used(i64::MAX)`, then the limit lowered to 0, through `set_limit` or
//! through a lower installation default. A reservation on that row is refused as `QuotaExceeded` too.

use crate::support;

use contracts::{QuotaLedger, QuotaLedgerError, Reserved};
use sqlx::{Connection, PgConnection};
use sunnycloud_quota::MAX_LIMIT_BYTES;
use support::{GIB, Harness, MIB, admin, in_tx, initialized, ledger, quota_row};
use uuid::Uuid;

const DEFAULT: i64 = 10 * GIB;
const USED: i64 = 300 * MIB;
const DATABASE_TEXT: [&str; 9] = [
    "SQLSTATE",
    "22003",
    "out of range",
    "bigint",
    "numeric",
    "overflow",
    "constraint",
    "violates",
    "quota_bytes_check",
];
const CHECK: &str = "SELECT pg_get_constraintdef(oid), convalidated FROM pg_constraint \
     WHERE conrelid = 'public.quota'::regclass AND conname = 'quota_bytes_check'";

type Row = (Option<i64>, i64, i64);

/// What each hostile call returned, with the row as it was right after the call.
struct Outcomes {
    huge: (Result<Reserved, QuotaLedgerError>, Row),
    negative: (Result<Reserved, QuotaLedgerError>, Row),
    min_delta: (Result<(), QuotaLedgerError>, Row),
    first: Result<Reserved, QuotaLedgerError>,
    past_max: (Result<Reserved, QuotaLedgerError>, Row),
    check_before: (String, bool),
    check_after: (String, bool),
}

async fn check(conn: &mut PgConnection) -> (String, bool) {
    sqlx::query_as(CHECK)
        .fetch_one(conn)
        .await
        .expect("read the CHECK constraint")
}

/// The first reservation of the pair fits; the second brings the sum to `i64::MAX + 1`.
fn pair(limit: i64) -> (i64, i64) {
    let first = (limit - USED) / 2 + 1;
    (first, i64::MAX - first + 1)
}

async fn run_hostile_calls(harness: &Harness, limit: i64) -> Outcomes {
    let account = Uuid::new_v4();
    initialized(harness, DEFAULT, account, Some(limit), USED, 0).await;
    let mut conn = harness.fixture_conn().await;
    let check_before = check(&mut conn).await;
    let ledger = ledger(DEFAULT);
    let (first_bytes, second_bytes) = pair(limit);

    let huge = in_tx(&harness.api, account, async |tx| {
        ledger.reserve(tx, account, i64::MAX).await
    })
    .await;
    let huge = (huge, quota_row(&mut conn, account).await);
    let negative = in_tx(&harness.api, account, async |tx| {
        ledger.reserve(tx, account, -1).await
    })
    .await;
    let negative = (negative, quota_row(&mut conn, account).await);
    let min_delta = in_tx(&harness.api, account, async |tx| {
        ledger.adjust_used(tx, account, i64::MIN).await
    })
    .await;
    let min_delta = (min_delta, quota_row(&mut conn, account).await);
    let (first, past_max) = in_tx(&harness.api, account, async |tx| {
        let first = ledger.reserve(tx, account, first_bytes).await;
        let second = ledger.reserve(tx, account, second_bytes).await;
        (first, second)
    })
    .await;
    let past_max = (past_max, quota_row(&mut conn, account).await);
    let check_after = check(&mut conn).await;
    conn.close().await.expect("close fixture connection");
    Outcomes {
        huge,
        negative,
        min_delta,
        first,
        past_max,
        check_before,
        check_after,
    }
}

fn assert_typed_without_database_text(error: &QuotaLedgerError) {
    assert!(
        !matches!(error, QuotaLedgerError::Unexpected(_)),
        "an untyped failure: {error:?}"
    );
    for text in [error.to_string(), format!("{error:?}")] {
        for word in DATABASE_TEXT {
            assert!(!text.contains(word), "{word} in {text:?}");
        }
    }
}

fn assert_valid(row: Row, limit: i64) {
    let (_, used, reserved) = row;
    assert!(used >= 0 && reserved >= 0, "{row:?}");
    assert!(
        i128::from(used) + i128::from(reserved) <= i128::from(limit),
        "{row:?} is above its limit"
    );
}

fn assert_refused_as_exceeded(result: &Result<Reserved, QuotaLedgerError>, row: Row, limit: i64) {
    let Err(error) = result else {
        panic!("expected a refusal, got {result:?}");
    };
    assert_typed_without_database_text(error);
    let QuotaLedgerError::QuotaExceeded {
        limit: seen_limit,
        used,
        reserved,
    } = error
    else {
        panic!("expected QuotaExceeded, got {error:?}");
    };
    assert_eq!((*seen_limit, *used, *reserved), (limit, row.1, row.2));
}

fn assert_invariant_violation<T: std::fmt::Debug>(result: &Result<T, QuotaLedgerError>) {
    let Err(error) = result else {
        panic!("expected a refusal, got {result:?}");
    };
    assert_typed_without_database_text(error);
    assert!(
        matches!(error, QuotaLedgerError::InvariantViolation),
        "{error:?}"
    );
}

fn assert_hostile_calls_were_typed_and_harmless(outcomes: &Outcomes, limit: i64) {
    let untouched = (Some(limit), USED, 0);
    let (first_bytes, _) = pair(limit);
    assert_refused_as_exceeded(&outcomes.huge.0, outcomes.huge.1, limit);
    assert_eq!(outcomes.huge.1, untouched);
    assert_invariant_violation(&outcomes.negative.0);
    assert_eq!(outcomes.negative.1, untouched);
    assert_invariant_violation(&outcomes.min_delta.0);
    assert_eq!(outcomes.min_delta.1, untouched);
    let granted = outcomes.first.as_ref().expect("the first of the pair fits");
    assert_eq!(granted.reserved_bytes, first_bytes);
    assert_refused_as_exceeded(&outcomes.past_max.0, outcomes.past_max.1, limit);
    assert_eq!(outcomes.past_max.1, (Some(limit), USED, first_bytes));
    for row in [
        outcomes.huge.1,
        outcomes.negative.1,
        outcomes.min_delta.1,
        outcomes.past_max.1,
    ] {
        assert_valid(row, limit);
    }
    assert_eq!(outcomes.check_after, outcomes.check_before);
    assert!(outcomes.check_after.1, "the CHECK is no longer validated");
    assert_eq!(
        outcomes.check_after.0,
        "CHECK (((used_bytes >= 0) AND (reserved_bytes >= 0)))"
    );
}

/// `hostile_counts_on_a_one_gib_account_return_typed_errors_and_leave_the_row_valid` and
/// `hostile_counts_on_an_account_limited_to_i64_max_return_typed_errors_and_leave_the_row_valid`: one account
/// each on one database.
#[tokio::test]
async fn hostile_counts_on_a_one_gib_and_on_an_i64_max_account_return_typed_errors_and_leave_the_row_valid()
 {
    // Arrange
    let harness = Harness::new().await;

    // Act
    let one_gib = run_hostile_calls(&harness, GIB).await;
    let i64_max = run_hostile_calls(&harness, i64::MAX).await;

    // Assert
    assert_hostile_calls_were_typed_and_harmless(&one_gib, GIB);
    assert_hostile_calls_were_typed_and_harmless(&i64_max, i64::MAX);
    harness.finish().await;
}

/// How the limit drops to 0 under an extreme usage: the account's own limit, or the installation default of an
/// account without one (a restart with a lower `default_quota`).
#[derive(Debug, Clone, Copy)]
enum Lowered {
    AccountLimit,
    InstallationDefault,
}

/// A reservation of 2^53 bytes granted under the largest limit, `adjust_used(i64::MAX)`, the limit lowered to 0, then
/// `reserve(1)` under the lowered limit. Returns that call's result, the row after it, and the CHECK before and after.
async fn reserve_under_a_lowered_limit(
    harness: &Harness,
    lowered: Lowered,
) -> (
    (Result<Reserved, QuotaLedgerError>, Row),
    [(String, bool); 2],
) {
    let account = Uuid::new_v4();
    initialized(harness, MAX_LIMIT_BYTES, account, None, 0, 0).await;
    let before = ledger(MAX_LIMIT_BYTES);
    let quota = admin(&harness.api, MAX_LIMIT_BYTES);
    if let Lowered::AccountLimit = lowered {
        quota
            .set_limit(account, Some(MAX_LIMIT_BYTES))
            .await
            .expect("largest limit");
    }
    in_tx(&harness.api, account, async |tx| {
        before
            .reserve(tx, account, MAX_LIMIT_BYTES)
            .await
            .expect("reservation under the largest limit");
        before
            .adjust_used(tx, account, i64::MAX)
            .await
            .expect("extreme usage");
    })
    .await;
    let after = match lowered {
        Lowered::AccountLimit => {
            quota
                .set_limit(account, Some(0))
                .await
                .expect("limit lowered to 0");
            before
        }
        Lowered::InstallationDefault => ledger(0),
    };
    let mut conn = harness.fixture_conn().await;
    let check_before = check(&mut conn).await;
    let refused = in_tx(&harness.api, account, async |tx| {
        after.reserve(tx, account, 1).await
    })
    .await;
    let row = quota_row(&mut conn, account).await;
    let check_after = check(&mut conn).await;
    conn.close().await.expect("close fixture connection");
    ((refused, row), [check_before, check_after])
}

fn assert_refused_and_unchanged(
    outcome: &(Result<Reserved, QuotaLedgerError>, Row),
    checks: &[(String, bool); 2],
    limit: Option<i64>,
) {
    let (refused, row) = outcome;
    assert_refused_as_exceeded(refused, *row, 0);
    assert_eq!(*row, (limit, i64::MAX, MAX_LIMIT_BYTES));
    assert_eq!(checks[1], checks[0]);
    assert!(checks[1].1, "the CHECK is no longer validated");
}

/// `reserve_after_the_account_limit_drops_under_an_extreme_usage_is_refused_typed` and
/// `reserve_after_the_installation_default_drops_under_an_extreme_usage_is_refused_typed`: one account each on one
/// database.
#[tokio::test]
async fn reserve_after_the_limit_or_the_installation_default_drops_under_an_extreme_usage_is_refused_typed()
 {
    // Arrange
    let harness = Harness::new().await;

    // Act
    let (account_outcome, account_checks) =
        reserve_under_a_lowered_limit(&harness, Lowered::AccountLimit).await;
    let (default_outcome, default_checks) =
        reserve_under_a_lowered_limit(&harness, Lowered::InstallationDefault).await;

    // Assert
    assert_refused_and_unchanged(&account_outcome, &account_checks, Some(0));
    assert_refused_and_unchanged(&default_outcome, &default_checks, None);
    harness.finish().await;
}
