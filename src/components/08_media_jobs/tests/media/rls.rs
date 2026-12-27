//! AC-3: the runtime role sees only the scoped account's `jobs` and `derived`
//! rows and none without a scope, and reads the installation-level `worker_status` in any scope. Rows are
//! written as the schema owner; every read is made as `sunnycloud`.
//!
//! The system-scope half of AC-3 (system scope sees all rows) is in `system_scope_repo.rs`, the only file of
//! this crate on `scripts/ci/run-system-allowlist.txt`.

use sc_db::Scope;
use sqlx::Connection;
use uuid::Uuid;

use crate::media::support::{
    API, DerivedRow, Fixture, JobRow, account_with_revision, blob, derived, job, worker_status,
};

const HASH: [u8; 32] = [3; 32];

pub struct Accounts {
    pub fixture: Fixture,
    pub a: Uuid,
    pub b: Uuid,
    pub job_a: Uuid,
    pub job_b: Uuid,
}

/// Two accounts, each with one job and one derived row, and two worker status rows.
pub async fn two_accounts() -> Accounts {
    let fixture = Fixture::new().await;
    let mut conn = fixture.owner_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let revision_a = account_with_revision(&mut conn, a, &HASH).await;
    let revision_b = account_with_revision(&mut conn, b, &HASH).await;
    let job_a = job(&mut conn, &JobRow::new(a, revision_a, &HASH))
        .await
        .expect("job of a");
    let job_b = job(&mut conn, &JobRow::new(b, revision_b, &HASH))
        .await
        .expect("job of b");
    for account in [a, b] {
        let blob_id = Uuid::new_v4();
        blob(&mut conn, blob_id, account).await;
        derived(
            &mut conn,
            &DerivedRow {
                account,
                content_hash: &HASH,
                kind: "thumb",
                params_version: 1,
                blob: blob_id,
            },
        )
        .await
        .expect("derived row");
    }
    worker_status(&mut conn, "worker-1").await;
    worker_status(&mut conn, "worker-2").await;
    conn.close().await.expect("close owner connection");
    Accounts {
        fixture,
        a,
        b,
        job_a,
        job_b,
    }
}

async fn visible(accounts: &Accounts, scope: Uuid, sql: &'static str) -> Vec<Uuid> {
    accounts
        .fixture
        .api
        .run(Scope::Account(scope), async |tx| {
            sqlx::query_scalar(sql).fetch_all(tx.conn()).await
        })
        .await
        .expect("scoped read")
}

const DERIVED_ACCOUNTS: &str = "SELECT account_id FROM derived ORDER BY account_id";
const JOB_IDS: &str = "SELECT id FROM jobs ORDER BY id";

/// AC-3: the scoped reads of `jobs` and `derived`: B sees none of A's derived rows, A sees only its own, B sees only
/// its own job and cannot change A's job or derived row, and a read with no scope set sees no job and no derived row.
#[tokio::test]
async fn scoped_reads_see_only_the_own_rows_and_no_scope_sees_none() {
    // Arrange
    let accounts = two_accounts().await;
    let mut conn = accounts.fixture.db.conn_as(API).await;

    // Act
    let b_derived = visible(&accounts, accounts.b, DERIVED_ACCOUNTS).await;
    let a_derived = visible(&accounts, accounts.a, DERIVED_ACCOUNTS).await;
    let b_jobs = visible(&accounts, accounts.b, JOB_IDS).await;
    let b_changed = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.b), async |tx| {
            let jobs = sqlx::query("UPDATE jobs SET attempts = attempts + 1 WHERE id = $1")
                .bind(accounts.job_a)
                .execute(tx.conn())
                .await?
                .rows_affected();
            let derived = sqlx::query("UPDATE derived SET size = 1 WHERE account_id = $1")
                .bind(accounts.a)
                .execute(tx.conn())
                .await?
                .rows_affected();
            Ok::<_, sqlx::Error>((jobs, derived))
        })
        .await
        .expect("scoped update");
    let unscoped_jobs: Vec<Uuid> = sqlx::query_scalar(JOB_IDS)
        .fetch_all(&mut conn)
        .await
        .expect("unscoped read");
    let unscoped_derived: Vec<Uuid> = sqlx::query_scalar(DERIVED_ACCOUNTS)
        .fetch_all(&mut conn)
        .await
        .expect("unscoped read");

    // Assert
    assert_eq!(
        b_derived,
        vec![accounts.b],
        "scoped to b sees none of the derived rows of a"
    );
    assert_eq!(
        a_derived,
        vec![accounts.a],
        "scoped to a sees only the derived row of a"
    );
    assert_eq!(
        b_jobs,
        vec![accounts.job_b],
        "scoped to b sees only the job of b"
    );
    assert_eq!(
        b_changed,
        (0, 0),
        "scoped to b cannot change the job or derived row of a"
    );
    assert!(unscoped_jobs.is_empty(), "no scope set: no job");
    assert!(unscoped_derived.is_empty(), "no scope set: no derived row");
    conn.close().await.expect("close api connection");
    accounts.fixture.finish().await;
}

#[tokio::test]
async fn worker_status_is_installation_level_and_visible_in_an_account_scope() {
    // Arrange
    let accounts = two_accounts().await;
    let mut conn = accounts.fixture.owner_conn().await;

    // Act
    let seen: Vec<String> = accounts
        .fixture
        .api
        .run(Scope::Account(accounts.a), async |tx| {
            sqlx::query_scalar("SELECT worker_id FROM worker_status ORDER BY worker_id")
                .fetch_all(tx.conn())
                .await
        })
        .await
        .expect("scoped read");
    let policies: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pg_policies WHERE tablename = 'worker_status'")
            .fetch_one(&mut conn)
            .await
            .expect("count policies");
    let rls: bool = sqlx::query_scalar(
        "SELECT relrowsecurity FROM pg_class WHERE oid = 'public.worker_status'::regclass",
    )
    .fetch_one(&mut conn)
    .await
    .expect("read rls flag");

    // Assert
    assert_eq!(seen, ["worker-1", "worker-2"]);
    assert_eq!(policies, 0);
    assert!(!rls);
    conn.close().await.expect("close owner connection");
    accounts.fixture.finish().await;
}

#[tokio::test]
async fn policies_admit_system_scope_next_to_the_account_match() {
    // Arrange
    let accounts = two_accounts().await;
    let mut conn = accounts.fixture.owner_conn().await;

    // Act
    let policies: Vec<(String, String)> = sqlx::query_as(
        "SELECT tablename::text, qual FROM pg_policies WHERE schemaname = 'public' \
         AND tablename IN ('jobs', 'derived') ORDER BY tablename",
    )
    .fetch_all(&mut conn)
    .await
    .expect("read the policies");

    // Assert
    assert_eq!(policies.len(), 2);
    for (table, qual) in policies {
        assert!(qual.contains("'system'"), "{table}: {qual}");
    }
    conn.close().await.expect("close owner connection");
    accounts.fixture.finish().await;
}
