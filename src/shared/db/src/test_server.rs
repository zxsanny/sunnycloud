//! Guard for the test setups that change a whole PostgreSQL server: they create roles and reset their passwords to a
//! value published in this repository, switch `fsync` off with `ALTER SYSTEM` and drop databases by name. They may do
//! that only on a throwaway test server, recognised by holding nothing but the databases a fresh server has and the
//! ones the test setups create (owner decision D15, 2026-12-05). Built for tests only (feature `test-server-guard`).

use sqlx::PgConnection;

/// The databases of a fresh PostgreSQL server.
const BUILT_IN: [&str; 3] = ["postgres", "template0", "template1"];
/// Name prefixes of the databases the test setups create (`sc_testdb`, the `sc_db` tests).
const TEST_PREFIXES: [&str; 2] = ["sc_testdb_", "sc_db_"];

/// Panics, before anything on the server is changed, when the server holds a database that is neither built in nor
/// made by a test setup.
pub async fn refuse_unless_test_server(conn: &mut PgConnection) {
    let names: Vec<String> =
        sqlx::query_scalar("SELECT datname::text FROM pg_database ORDER BY datname")
            .fetch_all(conn)
            .await
            .unwrap_or_else(|error| {
                panic!("list the databases of the DATABASE_URL server: {error}")
            });
    let foreign: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| {
            !BUILT_IN.contains(name) && !TEST_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
        })
        .collect();
    assert!(
        foreign.is_empty(),
        "DATABASE_URL names a server that also holds {}: the database tests reset role passwords, switch fsync off \
         and drop databases, so they run only on a throwaway PostgreSQL 18 server (scripts/ci/README.md). Point \
         DATABASE_URL at such a server; nothing on this one was changed",
        foreign.join(", ")
    );
}
