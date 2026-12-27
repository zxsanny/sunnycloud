//! ST-07a-1 (AZ-3772 AC-1): every statement of the ledger, the admin calls and the lifecycle hook is scoped by
//! account. Every method runs for account A while account B holds distinctive values; then each runs once for a
//! random id. B's row is compared byte for byte (row text, `xmin` and `ctid`, so not even a rewrite with equal values
//! passes), the random id is `NotFound` for the reads and `set_limit` and changes no row anywhere, and no log line at
//! any level holds B's id or values (nor A's while the random id runs). This binary holds this one test: the
//! capturing subscriber is installed on the test's thread, and a scoped default races with the callsite interest
//! cache when other tests run in parallel.

use crate::support;

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use contracts::{AccountLifecycleHook, QuotaAdminError, QuotaLedger, QuotaLedgerError, QuotaView};
use sc_observability::{Component, LineSink, LogConfig, LogFormat, subscriber};
use sqlx::{Connection, PgConnection};
use support::{GIB, Harness, MIB, account, admin, in_tx, initialized, ledger};
use tracing::Level;
use uuid::Uuid;

const DEFAULT: i64 = 10 * GIB;
// B's values are digit patterns that no id, timestamp or other value of this test contains.
const B_LIMIT: i64 = 9_191_919_191_919;
const B_USED: i64 = 4_242_424_242_421;
const B_RESERVED: i64 = 3_737_373_737;

const ROW: &str =
    "SELECT xmin::text || ' ' || ctid::text || ' ' || q::text FROM quota q WHERE account_id = $1";
const TABLE: &str = "SELECT coalesce(string_agg(xmin::text || ' ' || ctid::text || ' ' || q::text, ';' \
     ORDER BY account_id), '') FROM quota q";

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Lines {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl LineSink for Lines {
    fn write_line(&self, line: &str) -> io::Result<()> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.to_owned());
        Ok(())
    }
}

async fn row_bytes(conn: &mut PgConnection, id: Uuid) -> Option<String> {
    sqlx::query_scalar(ROW)
        .bind(id)
        .fetch_optional(conn)
        .await
        .expect("read the raw row")
}

async fn table_bytes(conn: &mut PgConnection) -> String {
    sqlx::query_scalar(TABLE)
        .fetch_one(conn)
        .await
        .expect("read the raw table")
}

/// What A's calls returned, in call order.
#[derive(Debug)]
struct ForA {
    ledger: [Result<(), QuotaLedgerError>; 3],
    view: Result<QuotaView, QuotaAdminError>,
    views: Vec<Uuid>,
    set_limit: Result<(), QuotaAdminError>,
    default_quota_bytes: i64,
    recompute: (i64, i64),
    repaired: bool,
    remaining: u64,
}

/// What the random id's calls returned.
#[derive(Debug)]
struct ForRandom {
    ledger: [Result<(), QuotaLedgerError>; 3],
    view: Result<QuotaView, QuotaAdminError>,
    views_empty: bool,
    set_limit: Result<(), QuotaAdminError>,
    recompute: Result<(), QuotaAdminError>,
    recompute_columns: Result<(), QuotaAdminError>,
    remaining: u64,
}

async fn every_method_for(harness: &Harness, a: Uuid) -> ForA {
    let (ledger, quota) = (ledger(DEFAULT), admin(&harness.api, DEFAULT));
    in_tx(&harness.api, a, async |tx| quota.initialize(tx, a).await)
        .await
        .expect("initialize A");
    let ledger_results = in_tx(&harness.api, a, async |tx| {
        [
            ledger.reserve(tx, a, 3 * MIB).await.map(drop),
            ledger.release_reservation(tx, a, 5 * MIB).await,
            ledger.adjust_used(tx, a, 7 * MIB).await,
        ]
    })
    .await;
    let view = quota.view(a).await;
    let views = quota.views(&[a]).await.expect("views of A");
    let set_limit = quota.set_limit(a, Some(2 * GIB)).await;
    let drift = contracts::QuotaAdmin::recompute(&quota, a, 0, 0, false)
        .await
        .expect("recompute A");
    let repaired = quota
        .recompute_columns(a, 0, 0, true)
        .await
        .expect("repair A")
        .found();
    let remaining = quota.erase_batch(a, 50).await.expect("erase A").remaining;
    ForA {
        ledger: ledger_results,
        view,
        views: views.into_keys().collect(),
        set_limit,
        default_quota_bytes: contracts::QuotaAdmin::default_quota_bytes(&quota).expect("a default"),
        recompute: (drift.stored, drift.computed),
        repaired,
        remaining,
    }
}

async fn every_method_for_random(harness: &Harness, random: Uuid) -> ForRandom {
    let (ledger, quota) = (ledger(DEFAULT), admin(&harness.api, DEFAULT));
    let ledger_results = in_tx(&harness.api, random, async |tx| {
        [
            ledger.reserve(tx, random, 1).await.map(drop),
            ledger.release_reservation(tx, random, 1).await,
            ledger.adjust_used(tx, random, 1).await,
        ]
    })
    .await;
    ForRandom {
        ledger: ledger_results,
        view: quota.view(random).await,
        views_empty: quota.views(&[random]).await.expect("views").is_empty(),
        set_limit: quota.set_limit(random, Some(GIB)).await,
        recompute: contracts::QuotaAdmin::recompute(&quota, random, 0, 0, false)
            .await
            .map(drop),
        recompute_columns: quota.recompute_columns(random, 0, 0, true).await.map(drop),
        remaining: quota
            .erase_batch(random, 50)
            .await
            .expect("erase random")
            .remaining,
    }
}

fn holding<'a>(lines: &'a [String], needles: &[String]) -> Vec<&'a String> {
    lines
        .iter()
        .filter(|line| needles.iter().any(|needle| line.contains(needle.as_str())))
        .collect()
}

#[tokio::test]
async fn every_call_for_one_account_or_a_random_id_leaves_another_account_untouched_and_unlogged() {
    // Arrange
    let harness = Harness::new().await;
    let (a, b, random) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    initialized(&harness, DEFAULT, b, Some(B_LIMIT), B_USED, B_RESERVED).await;
    let mut conn = harness.fixture_conn().await;
    account(&mut conn, a).await;
    let b_before = row_bytes(&mut conn, b).await.expect("B has a row");
    let lines = Lines::default();
    let (capture, _) = subscriber(
        LogConfig {
            format: LogFormat::Json,
            level: Level::TRACE,
            component: Component::Api,
        },
        support::clock_at_start(),
        Arc::new(lines.clone()),
    );
    let _guard = tracing::subscriber::set_default(capture);

    // Act
    let for_a = every_method_for(&harness, a).await;
    let lines_for_a = lines.take();
    let b_after_a = row_bytes(&mut conn, b).await;
    let table_before_random = table_bytes(&mut conn).await;
    let for_random = every_method_for_random(&harness, random).await;
    let lines_for_random = lines.take();
    let table_after_random = table_bytes(&mut conn).await;

    // Assert: B is untouched.
    assert_eq!(b_after_a.as_deref(), Some(b_before.as_str()));
    assert_eq!(table_after_random, table_before_random);
    assert!(
        table_after_random.contains(&b_before),
        "{table_after_random}"
    );
    // Every call for A acted on A.
    assert!(for_a.ledger.iter().all(Result::is_ok), "{for_a:?}");
    let expected_view = QuotaView {
        limit_bytes: None,
        effective_limit: DEFAULT,
        used: 7 * MIB,
        reserved: 0,
        shared_free: None,
    };
    assert_eq!(for_a.view.as_ref().ok(), Some(&expected_view), "{for_a:?}");
    assert_eq!(for_a.views, vec![a]);
    assert!(for_a.set_limit.is_ok(), "{for_a:?}");
    assert_eq!(for_a.default_quota_bytes, DEFAULT);
    assert_eq!(for_a.recompute, (7 * MIB, 0));
    assert!(for_a.repaired);
    assert_eq!(for_a.remaining, 0);
    assert_eq!(row_bytes(&mut conn, a).await, None, "erase removed A's row");
    // The random id finds nothing and changes nothing.
    assert!(
        matches!(for_random.view, Err(QuotaAdminError::NotFound)),
        "{for_random:?}"
    );
    assert!(matches!(
        for_random.set_limit,
        Err(QuotaAdminError::NotFound)
    ));
    assert!(matches!(
        for_random.recompute,
        Err(QuotaAdminError::NotFound)
    ));
    assert!(matches!(
        for_random.recompute_columns,
        Err(QuotaAdminError::NotFound)
    ));
    assert!(for_random.views_empty);
    assert_eq!(for_random.remaining, 0);
    for result in &for_random.ledger {
        let Err(QuotaLedgerError::Unexpected(fault)) = result else {
            panic!("expected the missing-row failure, got {result:?}");
        };
        assert_eq!(
            fault.to_string(),
            format!("quota row missing for account {random}")
        );
    }
    // No line holds B, and none of the random id's lines holds A.
    let b_needles = [
        b.to_string(),
        B_LIMIT.to_string(),
        B_USED.to_string(),
        B_RESERVED.to_string(),
    ];
    let a_lines = holding(&lines_for_a, &[a.to_string()]);
    assert!(
        a_lines.len() >= 4,
        "clamp, limit and two drift lines: {lines_for_a:?}"
    );
    assert_eq!(holding(&lines_for_a, &b_needles), Vec::<&String>::new());
    assert_eq!(
        holding(&lines_for_random, &b_needles),
        Vec::<&String>::new()
    );
    assert_eq!(
        holding(&lines_for_random, &[a.to_string()]),
        Vec::<&String>::new()
    );
    conn.close().await.expect("close fixture connection");
    harness.finish().await;
}
