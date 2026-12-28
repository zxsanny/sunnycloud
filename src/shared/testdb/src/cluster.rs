//! Cluster-level setup shared by every test database: the two roles, the migrated template and the stale-database sweep.

use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sc_db::{Db, DbRole, Migrator};
use sqlx::postgres::PgConnectOptions;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use tokio::sync::OnceCell;

use crate::{API, MIGRATOR, db_config};

const TEMPLATE_PREFIX: &str = "sc_testdb_tpl_";
pub(crate) const NAME_PREFIX: &str = "sc_testdb_t_";
pub(crate) const PASSWORD: &str = "sc_db_test_password";
const SETUP_LOCK: i64 = 0x5cdb_0001;
const STALE_AFTER_SECS: u64 = 3600;
pub(crate) const IDLE_POLL: Duration = Duration::from_millis(10);
/// Pool connections close within milliseconds once the pool is dropped; a count that has not fallen for this long
/// belongs to a pool that is still alive (a leak the caller asserts on), so waiting longer only costs time.
pub(crate) const IDLE_STALL: Duration = Duration::from_millis(1000);
/// Upper bound of the wait while the count keeps falling.
pub(crate) const IDLE_LIMIT: Duration = Duration::from_secs(10);

static CLUSTER: OnceCell<()> = OnceCell::const_new();

pub(crate) fn admin_options(database: &str) -> PgConnectOptions {
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        panic!(
            "DATABASE_URL is not set: the database tests need the URL of a PostgreSQL 18 superuser, \
             e.g. postgres://postgres:postgres@127.0.0.1:5432/postgres"
        )
    });
    url.parse::<PgConnectOptions>()
        .unwrap_or_else(|error| panic!("DATABASE_URL is not a postgres URL: {error}"))
        .database(database)
}

pub(crate) async fn admin_conn(database: &str) -> PgConnection {
    PgConnection::connect_with(&admin_options(database))
        .await
        .unwrap_or_else(|error| panic!("cannot connect to {database} as the superuser: {error}"))
}

pub(crate) async fn exec(conn: &mut PgConnection, sql: String) {
    sqlx::raw_sql(AssertSqlSafe(sql.clone()))
        .execute(conn)
        .await
        .unwrap_or_else(|error| panic!("test setup statement failed: {error}\n{sql}"));
}

async fn advisory(conn: &mut PgConnection, function: &str) {
    sqlx::query(AssertSqlSafe(format!("SELECT {function}($1)")))
        .bind(SETUP_LOCK)
        .execute(conn)
        .await
        .unwrap_or_else(|error| panic!("{function}: {error}"));
}

pub(crate) fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before 1970")
        .as_secs()
}

/// Hash of the migration files, so a changed set of migrations never reuses an old template.
fn migrations_hash() -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", dir.display()))
        .map(|entry| entry.expect("migration entry").path())
        .collect();
    names.sort();
    let mut hasher = DefaultHasher::new();
    for path in names {
        hasher.write(path.file_name().expect("file name").as_encoded_bytes());
        hasher.write(&std::fs::read(&path).expect("read migration"));
    }
    hasher.write(replication_admin_sql().as_bytes());
    format!("{:016x}", hasher.finish())
}

/// `deploy/postgres/initdb.d/20-replication-admin.sql`, which every deployed database gets from the superuser before
/// `migrate` (AZ-4518, decision D24); each template gets it the same way.
fn replication_admin_sql() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../deploy/postgres/initdb.d/20-replication-admin.sql");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

pub(crate) fn template_name() -> String {
    format!("{TEMPLATE_PREFIX}{}", migrations_hash())
}

/// Runs a `CREATE DATABASE` while no setup is under way. The lock is shared: PostgreSQL copies one source into several
/// new databases at once, only a session on the source stops it, and those exist only during the setup.
pub(crate) async fn exec_beside_clones(sql: String) {
    ensure_cluster().await;
    let mut conn = admin_conn("postgres").await;
    advisory(&mut conn, "pg_advisory_lock_shared").await;
    exec(&mut conn, sql).await;
    advisory(&mut conn, "pg_advisory_unlock_shared").await;
}

pub(crate) async fn ensure_cluster() {
    CLUSTER.get_or_init(setup_cluster).await;
}

async fn setup_cluster() {
    let mut conn = admin_conn("postgres").await;
    sc_db::test_server::refuse_unless_test_server(&mut conn).await;
    if is_set_up(&mut conn).await {
        return;
    }
    advisory(&mut conn, "pg_advisory_lock").await;
    relax_server(&mut conn).await;
    shorten_admin_login(&mut conn).await;
    let app = "LOGIN NOSUPERUSER NOBYPASSRLS NOCREATEDB NOCREATEROLE NOREPLICATION";
    for role in [MIGRATOR, API] {
        exec(
            &mut conn,
            format!(
                "DO $$ BEGIN IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = '{role}') \
                 THEN CREATE ROLE {role} {app}; END IF; END $$; \
                 ALTER ROLE {role} {app} PASSWORD '{PASSWORD}'"
            ),
        )
        .await;
    }
    drop_stale_databases(&mut conn).await;
    ensure_template(&mut conn).await;
    advisory(&mut conn, "pg_advisory_unlock").await;
}

/// Whether an earlier test process did all of [`setup_cluster`]. Every test is a process of its own, so without this
/// check each one would repeat the setup, one after the other under the lock. The template is made last, so the role
/// passwords are set when it exists.
async fn is_set_up(conn: &mut PgConnection) -> bool {
    let roles: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_roles WHERE rolname IN ($1, $2) AND rolcanlogin AND NOT rolsuper \
         AND NOT rolbypassrls AND NOT rolcreatedb AND NOT rolcreaterole AND NOT rolreplication",
    )
    .bind(MIGRATOR)
    .bind(API)
    .fetch_one(&mut *conn)
    .await
    .expect("role lookup");
    if roles != 2 || !template_exists(conn).await || !stale_databases(conn).await.is_empty() {
        return false;
    }
    for (name, value) in SETTINGS {
        if current_setting(conn, name).await != value {
            return false;
        }
    }
    true
}

// `synchronous_commit` stays on: with it off, hint bits wait for the commit record to be flushed, so the `VACUUM`
// right after a bulk insert cannot mark pages all-visible and the plan tests (index-only scans) see other plans.
// `max_slot_wal_keep_size` is not about durability: the replication functions refuse to make a slot while it is
// unbounded (AZ-4518 AC-7), as every deployed database bounds it, so the test server bounds it too.
// `scram_iterations`: a login hashes the password that many times in the test process, 30 ms unoptimised at the default
// 4,096, and a database test logs in about six times. It counts for passwords set from then on.
const SETTINGS: [(&str, &str); 4] = [
    ("scram_iterations", "1"),
    ("fsync", "off"),
    ("full_page_writes", "off"),
    ("max_slot_wal_keep_size", "1GB"),
];

/// `DATABASE_URL` is a throwaway test server (checked by `refuse_unless_test_server` first), so [`SETTINGS`] are changed
/// once. The durability settings: every test ends with `DROP DATABASE`, which forces a checkpoint, and
/// with `fsync` on each of those waits for the disk to flush the files of every clone made since the last one
/// (about a second each on a loaded host, 1,700 times per run). A crashed server loses its test databases only.
async fn relax_server(conn: &mut PgConnection) {
    let mut changed = false;
    for (name, value) in SETTINGS {
        if current_setting(conn, name).await != value {
            exec(conn, format!("ALTER SYSTEM SET {name} = '{value}'")).await;
            changed = true;
        }
    }
    if !changed {
        return;
    }
    exec(conn, "SELECT pg_reload_conf()".to_owned()).await;
    for (name, value) in SETTINGS {
        let mut waited = Duration::ZERO;
        while current_setting(conn, name).await != value {
            assert!(waited < IDLE_LIMIT, "the server did not reload {name}");
            tokio::time::sleep(IDLE_POLL).await;
            waited += IDLE_POLL;
        }
    }
}

/// Stores the superuser's own password again, so its logins hash only once too. A password with other characters is
/// written percent-encoded in the URL; it stays as it is and its logins only take longer.
async fn shorten_admin_login(conn: &mut PgConnection) {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL was read to connect");
    let password = url
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('@'))
        .and_then(|(user, _)| user.split_once(':'))
        .map(|(_, password)| password)
        .filter(|password| !password.is_empty())
        .filter(|password| {
            password
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        });
    if let Some(password) = password {
        exec(
            conn,
            format!("ALTER ROLE CURRENT_USER PASSWORD '{password}'"),
        )
        .await;
    }
}

async fn current_setting(conn: &mut PgConnection, name: &str) -> String {
    sqlx::query_scalar("SELECT current_setting($1)")
        .bind(name)
        .fetch_one(conn)
        .await
        .unwrap_or_else(|error| panic!("read {name}: {error}"))
}

/// Test databases are named `sc_testdb_t_<unix seconds>_<uuid>`; one left by a panicked test is dropped by the
/// next run an hour later. Templates of earlier migration sets are dropped at once.
async fn drop_stale_databases(conn: &mut PgConnection) {
    for name in stale_databases(conn).await {
        exec(conn, format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)")).await;
    }
}

async fn stale_databases(conn: &mut PgConnection) -> Vec<String> {
    let current = template_name();
    let mut names: Vec<String> = sqlx::query_scalar(
        r"SELECT datname::text FROM pg_database
          WHERE datname LIKE 'sc\_testdb\_t\_%' OR datname LIKE 'sc\_testdb\_tpl\_%'",
    )
    .fetch_all(&mut *conn)
    .await
    .expect("list test databases");
    let now = unix_seconds();
    names.retain(|name| {
        if name.starts_with(TEMPLATE_PREFIX) {
            *name != current
        } else {
            name.split('_')
                .nth(3)
                .and_then(|seconds| seconds.parse::<u64>().ok())
                .is_some_and(|created| now.saturating_sub(created) > STALE_AFTER_SECS)
        }
    });
    names
}

async fn template_exists(conn: &mut PgConnection) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT FROM pg_database WHERE datname = $1)")
        .bind(template_name())
        .fetch_one(conn)
        .await
        .expect("template lookup")
}

/// The schema setup of `deploy/postgres/initdb.d/10-roles.sh`: `public` owned by the migrator, `CREATE` revoked
/// from PUBLIC.
pub(crate) async fn prepare_schema(database: &str) {
    let mut conn = admin_conn(database).await;
    exec(
        &mut conn,
        format!(
            "ALTER SCHEMA public OWNER TO {MIGRATOR}; REVOKE CREATE ON SCHEMA public FROM PUBLIC"
        ),
    )
    .await;
    conn.close().await.expect("close schema setup connection");
}

/// Builds the template once per migration set: the schema setup, then every embedded migration through the real
/// `Migrator` as the migrator role. A database can be a template source only with no sessions on it.
async fn ensure_template(conn: &mut PgConnection) {
    if template_exists(conn).await {
        return;
    }
    let template = template_name();
    let build = format!("{template}_build");
    exec(
        conn,
        format!("DROP DATABASE IF EXISTS {build} WITH (FORCE)"),
    )
    .await;
    exec(conn, format!("CREATE DATABASE {build}")).await;
    prepare_schema(&build).await;
    let mut admin = admin_conn(&build).await;
    exec(&mut admin, replication_admin_sql()).await;
    admin
        .close()
        .await
        .expect("close replication admin setup connection");
    let migrator = Db::connect(&db_config(&build), DbRole::Migrator)
        .await
        .expect("connect the template build as the migrator");
    Migrator::run_pending(&migrator)
        .await
        .expect("apply the embedded migrations to the template");
    drop(migrator);
    wait_for_no_sessions(conn, &build).await;
    exec(conn, format!("ALTER DATABASE {build} RENAME TO {template}")).await;
}

pub(crate) async fn sessions_on(conn: &mut PgConnection, database: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = $1")
        .bind(database)
        .fetch_one(conn)
        .await
        .expect("count sessions")
}

/// Polls until the pool's connections are gone; a leak fails with the count.
async fn wait_for_no_sessions(conn: &mut PgConnection, database: &str) {
    let count = sessions_after_close(conn, database).await;
    assert!(
        count == 0,
        "{count} connections to {database} are still open"
    );
}

/// Sessions left on `database` after waiting for the server to see the dropped pools close: returns at zero, or
/// when the count has not fallen for [`IDLE_STALL`], or after [`IDLE_LIMIT`].
pub(crate) async fn sessions_after_close(conn: &mut PgConnection, database: &str) -> i64 {
    let started = Instant::now();
    let mut last_fall = started;
    let mut count = sessions_on(conn, database).await;
    while count > 0 && last_fall.elapsed() < IDLE_STALL && started.elapsed() < IDLE_LIMIT {
        tokio::time::sleep(IDLE_POLL).await;
        let now = sessions_on(conn, database).await;
        if now < count {
            last_fall = Instant::now();
        }
        count = now;
    }
    count
}
