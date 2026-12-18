//! AZ-4518 replication logins and slots on a real PostgreSQL 18 with the real roles: the one test the task names as
//! the exception to the no-infrastructure-tests direction, because it proves the PostgreSQL 16+ rules the design rests
//! on (a NOLOGIN CREATEROLE REPLICATION role makes, re-passwords and drops only its own logins, through SECURITY DEFINER
//! functions the API role executes). Each test database tags its names with its own name, so tests never see each
//! other's logins. Ending a live replication stream on removal was checked by hand (batch 250 report): the test
//! server's clients do not stream WAL.

use contracts::{ReplicationAccess, ReplicationAccessError, ScramVerifier};
use sc_testdb::TestDb;
use sunnycloud_data_server::MainReplication;
use uuid::Uuid;

const VERIFIER: &str = "SCRAM-SHA-256$4096:c2FsdHNhbHRzYWx0$aGFzaGhhc2hoYXNoaGFzaGhhc2hoYXNoaGFzaGhhc2g=:\
aGFzaGhhc2hoYXNoaGFzaGhhc2hoYXNoaGFzaGhhc2g=";

async fn count(db: &TestDb, sql: String) -> i64 {
    db.admin_count(&sql).await
}

async fn login_exists(db: &TestDb, login: &str) -> bool {
    count(
        db,
        format!("SELECT count(*) FROM pg_roles WHERE rolname = '{login}'"),
    )
    .await
        == 1
}

async fn slot_exists(db: &TestDb, slot: &str) -> bool {
    count(
        db,
        format!("SELECT count(*) FROM pg_replication_slots WHERE slot_name = '{slot}'"),
    )
    .await
        == 1
}

async fn data_server_row(db: &TestDb, state: &str) -> Uuid {
    let id = Uuid::new_v4();
    let enrolled = state == "enrolled";
    db.admin_exec(&format!(
        "INSERT INTO data_servers (id, name, state, added_at, join_code_hash, join_code_expires_at, enrolled_at, \
         token_hash, public_key, confirmed_key_ids, epoch_at_enrol) VALUES ('{id}', 'fixture', '{state}', \
         '2026-12-18T10:00:00Z', {join}, {expires}, {enrolled_at}, {token}, {key}, '{{}}', {epoch})",
        join = if enrolled { "NULL" } else { "decode(repeat('01', 32), 'hex')" },
        expires = if enrolled { "NULL" } else { "'2026-12-18T11:00:00Z'" },
        enrolled_at = if enrolled { "'2026-12-18T10:00:00Z'" } else { "NULL" },
        token = if enrolled { "decode(repeat('02', 32), 'hex')" } else { "NULL" },
        key = if enrolled { "decode(repeat('03', 1216), 'hex')" } else { "NULL" },
        epoch = if enrolled { "1" } else { "NULL" },
    ))
    .await;
    id
}

#[tokio::test]
async fn create_makes_a_replication_login_and_its_slot_once() {
    // Arrange
    let db = TestDb::clone_template().await;
    let replication = MainReplication::new(db.api().await);
    let id = Uuid::new_v4();

    // Act
    let first = replication.create(id).await.expect("create");
    let again = replication.create(id).await.expect("create again");

    // Assert
    assert_eq!(first, again, "idempotent");
    assert!(login_exists(&db, &first.login_name).await, "login");
    assert!(slot_exists(&db, &first.slot_name).await, "slot");
    let attributes = count(
        &db,
        format!(
            "SELECT count(*) FROM pg_authid WHERE rolname = '{}' AND rolcanlogin AND rolreplication \
             AND NOT rolsuper AND NOT rolcreaterole AND NOT rolbypassrls AND NOT rolinherit \
             AND rolconnlimit = 4 AND rolpassword IS NULL",
            first.login_name
        ),
    )
    .await;
    assert_eq!(
        attributes, 1,
        "a replication login without a usable password"
    );
    replication.remove(id).await.expect("clean up");
    db.drop_db().await;
}

#[tokio::test]
async fn set_verifier_re_passwords_an_existing_login_and_never_creates_one() {
    // Arrange
    let db = TestDb::clone_template().await;
    let replication = MainReplication::new(db.api().await);
    let id = Uuid::new_v4();
    let login = replication.create(id).await.expect("create");
    let verifier = ScramVerifier(VERIFIER.to_owned());

    // Act
    let set = replication.set_verifier(id, &verifier).await;
    let absent = replication.set_verifier(Uuid::new_v4(), &verifier).await;

    // Assert
    assert!(set.is_ok(), "existing login: {set:?}");
    assert!(
        matches!(absent, Err(ReplicationAccessError::LoginAbsent)),
        "absent login: {absent:?}"
    );
    let stored = count(
        &db,
        format!(
            "SELECT count(*) FROM pg_authid WHERE rolname = '{}' AND rolpassword = '{VERIFIER}'",
            login.login_name
        ),
    )
    .await;
    assert_eq!(stored, 1, "the verifier is stored as given");
    replication.remove(id).await.expect("clean up");
    db.drop_db().await;
}

#[tokio::test]
async fn remove_drops_the_login_and_slot_and_sweeps_those_without_an_enrolled_row() {
    // Arrange
    let db = TestDb::clone_template().await;
    let replication = MainReplication::new(db.api().await);
    let enrolled = data_server_row(&db, "enrolled").await;
    let waiting = data_server_row(&db, "waiting_for_join").await;
    let revoked = Uuid::new_v4();
    let kept = replication.create(enrolled).await.expect("create enrolled");
    let joining = replication.create(waiting).await.expect("create joining");
    let stale = replication.create(revoked).await.expect("create stale");
    let gone = Uuid::new_v4();
    let removed = replication.create(gone).await.expect("create removed");

    // Act
    replication.remove(gone).await.expect("remove");
    let again = replication.remove(gone).await;

    // Assert
    assert!(again.is_ok(), "a removed one is not an error: {again:?}");
    assert!(
        !login_exists(&db, &removed.login_name).await,
        "removed login"
    );
    assert!(!slot_exists(&db, &removed.slot_name).await, "removed slot");
    assert!(!login_exists(&db, &stale.login_name).await, "swept login");
    assert!(!slot_exists(&db, &stale.slot_name).await, "swept slot");
    assert!(login_exists(&db, &kept.login_name).await, "enrolled kept");
    assert!(
        slot_exists(&db, &kept.slot_name).await,
        "enrolled slot kept"
    );
    assert!(login_exists(&db, &joining.login_name).await, "joining kept");
    replication.remove(enrolled).await.expect("clean up");
    replication.remove(waiting).await.expect("clean up");
    db.drop_db().await;
}
