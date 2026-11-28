//! ST-07a-3 (AZ-3772 AC-3): the runtime role `sunnycloud` cannot change the quota table. `ALTER TABLE quota DROP
//! CONSTRAINT` of each of the table's constraints and `TRUNCATE quota` are refused with permission denied (SQLSTATE
//! 42501), on a plain connection as the role and through the API pool inside an account scope (the way every
//! component statement runs); the constraints and the row are still there afterwards.

mod support;

use sc_db::{DbError, RunError, Scope};
use sqlx::{Connection, PgConnection};
use support::{GIB, Harness, MIB, account_with_quota, quota_row};
use uuid::Uuid;

const PERMISSION_DENIED: &str = "42501";
/// The constraints the migration declares; PostgreSQL 18 also lists each `NOT NULL` as a constraint, and every one
/// of them is attacked.
const TABLE_CONSTRAINTS: [&str; 3] = ["quota_pkey", "quota_account_id_fkey", "quota_bytes_check"];

const CONSTRAINTS: &str = "SELECT conname::text, pg_get_constraintdef(oid), convalidated FROM pg_constraint \
     WHERE conrelid = 'public.quota'::regclass ORDER BY conname";

type Constraint = (String, String, bool);

async fn constraints(conn: &mut PgConnection) -> Vec<Constraint> {
    sqlx::query_as(CONSTRAINTS)
        .fetch_all(conn)
        .await
        .expect("list quota constraints")
}

/// The statements of the attack: one `DROP CONSTRAINT` per constraint the table has, then `TRUNCATE`.
fn attacks(constraints: &[Constraint]) -> Vec<String> {
    constraints
        .iter()
        .map(|(name, _, _)| format!("ALTER TABLE quota DROP CONSTRAINT {name}"))
        .chain(["TRUNCATE quota".to_owned()])
        .collect()
}

fn sqlstate(error: &sqlx::Error) -> String {
    error
        .as_database_error()
        .and_then(|database| database.code())
        .map(|code| code.into_owned())
        .unwrap_or_else(|| format!("not a database error: {error}"))
}

struct Table {
    harness: Harness,
    account: Uuid,
    before: Vec<Constraint>,
}

async fn table_with_one_row() -> Table {
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let account = Uuid::new_v4();
    account_with_quota(&mut conn, account, Some(GIB), 3 * MIB, MIB).await;
    let before = constraints(&mut conn).await;
    conn.close().await.expect("close fixture connection");
    Table {
        harness,
        account,
        before,
    }
}

impl Table {
    /// The constraints and the row as the schema owner sees them after the attack.
    async fn after(&self) -> (Vec<Constraint>, (Option<i64>, i64, i64)) {
        let mut conn = self.harness.fixture_conn().await;
        let state = (
            constraints(&mut conn).await,
            quota_row(&mut conn, self.account).await,
        );
        conn.close().await.expect("close fixture connection");
        state
    }
}

#[tokio::test]
async fn runtime_role_on_a_plain_connection_cannot_drop_a_quota_constraint_or_truncate() {
    // Arrange
    let table = table_with_one_row().await;
    let statements = attacks(&table.before);
    let mut conn = table.harness.db.conn_as(support::API).await;

    // Act
    let mut refusals = Vec::new();
    for statement in &statements {
        let result = sqlx::raw_sql(sqlx::AssertSqlSafe(statement.clone()))
            .execute(&mut conn)
            .await;
        refusals.push((
            statement.clone(),
            result.map(drop).map_err(|e| sqlstate(&e)),
        ));
    }
    conn.close().await.expect("close api connection");
    let after = table.after().await;

    // Assert
    let names: Vec<&str> = table
        .before
        .iter()
        .map(|(name, _, _)| name.as_str())
        .collect();
    for name in TABLE_CONSTRAINTS {
        assert!(names.contains(&name), "{name} missing from {names:?}");
    }
    for (statement, result) in refusals {
        assert_eq!(result, Err(PERMISSION_DENIED.to_owned()), "{statement}");
    }
    assert_eq!(after, (table.before, (Some(GIB), 3 * MIB, MIB)));
    table.harness.finish().await;
}

#[tokio::test]
async fn runtime_role_through_the_api_pool_in_an_account_scope_cannot_drop_a_quota_constraint_or_truncate()
 {
    // Arrange
    let table = table_with_one_row().await;
    let statements = attacks(&table.before);
    let api = &table.harness.api;

    // Act
    let mut refusals = Vec::new();
    for statement in &statements {
        let result = api
            .run(Scope::Account(table.account), async |tx| {
                sqlx::raw_sql(sqlx::AssertSqlSafe(statement.clone()))
                    .execute(tx.conn())
                    .await?;
                Ok::<_, DbError>(())
            })
            .await;
        refusals.push((statement.clone(), result));
    }
    let after = table.after().await;

    // Assert
    for (statement, result) in refusals {
        let Err(RunError::Closure(DbError::Other(text))) = result else {
            panic!("{statement}: expected a refusal, got {result:?}");
        };
        assert!(
            text.starts_with(&format!("SQLSTATE {PERMISSION_DENIED}:")),
            "{statement}: {text}"
        );
    }
    assert_eq!(after, (table.before, (Some(GIB), 3 * MIB, MIB)));
    table.harness.finish().await;
}
