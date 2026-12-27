//! AC-2: the unique job key, the unique derived key and blob id, a collected revision clearing only its jobs'
//! revision (AZ-4332), the generated lane, and the account match of every composite reference.

use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::media::support::{
    DerivedRow, Fixture, JobRow, account_with_revision, blob, constraint, derived, job, sqlstate,
};

const UNIQUE_VIOLATION: &str = "23505";
const FOREIGN_KEY_REFUSALS: [&str; 2] = ["23503", "23001"];
const GENERATED_COLUMN_WRITE: &str = "428C9";
const HASH: [u8; 32] = [7; 32];

async fn lane_of(conn: &mut PgConnection, id: Uuid) -> String {
    sqlx::query_scalar("SELECT lane FROM jobs WHERE id = $1")
        .bind(id)
        .fetch_one(conn)
        .await
        .expect("read lane")
}

/// (jobs of `revision`, jobs of `account` with no revision).
async fn job_counts(conn: &mut PgConnection, account: Uuid, revision: Uuid) -> (i64, i64) {
    sqlx::query_as(
        "SELECT count(*) FILTER (WHERE revision_id = $2), count(*) FILTER (WHERE revision_id IS NULL) \
         FROM jobs WHERE account_id = $1",
    )
    .bind(account)
    .bind(revision)
    .fetch_one(conn)
    .await
    .expect("count jobs")
}

/// AC-2 on one database, one account (or account pair) per case so no case sees another's rows: a second job with
/// the same account, kind, hash and params version is refused; the same content in two accounts makes two jobs; a
/// second derived row with the same key or the same blob is refused; deleting a revision keeps its jobs without a
/// revision and leaves the others; the lane is image for stills and video for poster and transcode; a lane cannot be
/// written; a job or a derived row cannot name another account's revision or blob.
#[tokio::test]
async fn the_unique_keys_the_generated_lane_and_the_account_match_of_the_references_hold() {
    // Arrange
    let fixture = Fixture::new().await;
    let mut conn = fixture.owner_conn().await;
    let unique_job_account = Uuid::new_v4();
    let unique_job_revision = account_with_revision(&mut conn, unique_job_account, &HASH).await;
    let (same_a, same_b) = (Uuid::new_v4(), Uuid::new_v4());
    let same_revision_a = account_with_revision(&mut conn, same_a, &HASH).await;
    let same_revision_b = account_with_revision(&mut conn, same_b, &HASH).await;
    let derived_account = Uuid::new_v4();
    account_with_revision(&mut conn, derived_account, &HASH).await;
    let (first_blob, second_blob, third_blob) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    for id in [first_blob, second_blob, third_blob] {
        blob(&mut conn, id, derived_account).await;
    }
    let (revision_owner, revision_other) = (Uuid::new_v4(), Uuid::new_v4());
    let revision_of_owner = account_with_revision(&mut conn, revision_owner, &HASH).await;
    let revision_of_other = account_with_revision(&mut conn, revision_other, &HASH).await;
    let lane_account = Uuid::new_v4();
    let lane_revision = account_with_revision(&mut conn, lane_account, &HASH).await;
    let write_lane_account = Uuid::new_v4();
    let write_lane_revision = account_with_revision(&mut conn, write_lane_account, &HASH).await;
    let (foreign_a, foreign_b) = (Uuid::new_v4(), Uuid::new_v4());
    let foreign_revision_a = account_with_revision(&mut conn, foreign_a, &HASH).await;
    account_with_revision(&mut conn, foreign_b, &[8; 32]).await;
    let blob_b = Uuid::new_v4();
    blob(&mut conn, blob_b, foreign_b).await;

    // Act
    // unique job key
    let row = JobRow::new(unique_job_account, unique_job_revision, &HASH);
    job(&mut conn, &row).await.expect("first job");
    let duplicate = job(&mut conn, &row).await;
    let other_params = job(
        &mut conn,
        &JobRow {
            params_version: 2,
            ..JobRow::new(unique_job_account, unique_job_revision, &HASH)
        },
    )
    .await;
    let other_kind = job(
        &mut conn,
        &JobRow {
            kind: "poster",
            ..JobRow::new(unique_job_account, unique_job_revision, &HASH)
        },
    )
    .await;
    // the same content in two accounts
    let first = job(&mut conn, &JobRow::new(same_a, same_revision_a, &HASH)).await;
    let second = job(&mut conn, &JobRow::new(same_b, same_revision_b, &HASH)).await;
    // unique derived key and blob id
    let derived_row = DerivedRow {
        account: derived_account,
        content_hash: &HASH,
        kind: "thumb",
        params_version: 1,
        blob: first_blob,
    };
    derived(&mut conn, &derived_row)
        .await
        .expect("first derived row");
    let same_key = derived(
        &mut conn,
        &DerivedRow {
            blob: second_blob,
            ..derived_row
        },
    )
    .await;
    let same_blob = derived(
        &mut conn,
        &DerivedRow {
            kind: "preview",
            ..derived_row
        },
    )
    .await;
    let other_derived_kind = derived(
        &mut conn,
        &DerivedRow {
            kind: "preview",
            blob: third_blob,
            ..derived_row
        },
    )
    .await;
    // revision delete
    for kind in ["stills", "poster", "transcode"] {
        job(
            &mut conn,
            &JobRow {
                kind,
                ..JobRow::new(revision_owner, revision_of_owner, &HASH)
            },
        )
        .await
        .expect("job of the revision owner");
    }
    job(
        &mut conn,
        &JobRow::new(revision_other, revision_of_other, &HASH),
    )
    .await
    .expect("job of the other account");
    let before_delete = (
        job_counts(&mut conn, revision_owner, revision_of_owner).await,
        job_counts(&mut conn, revision_other, revision_of_other).await,
    );
    sqlx::query("DELETE FROM revisions WHERE id = $1")
        .bind(revision_of_owner)
        .execute(&mut conn)
        .await
        .expect("delete the revision");
    let after_delete = (
        job_counts(&mut conn, revision_owner, revision_of_owner).await,
        job_counts(&mut conn, revision_other, revision_of_other).await,
    );
    // generated lane
    let mut lanes = Vec::new();
    for kind in ["stills", "poster", "transcode"] {
        let id = job(
            &mut conn,
            &JobRow {
                kind,
                ..JobRow::new(lane_account, lane_revision, &HASH)
            },
        )
        .await
        .expect("job");
        lanes.push((kind, lane_of(&mut conn, id).await));
    }
    // lane not writable
    let lane_job = job(
        &mut conn,
        &JobRow::new(write_lane_account, write_lane_revision, &HASH),
    )
    .await
    .expect("job");
    let lane_update = sqlx::query("UPDATE jobs SET lane = 'video' WHERE id = $1")
        .bind(lane_job)
        .execute(&mut conn)
        .await;
    // composite references
    let foreign_revision = job(
        &mut conn,
        &JobRow::new(foreign_b, foreign_revision_a, &HASH),
    )
    .await;
    let foreign_blob = derived(
        &mut conn,
        &DerivedRow {
            account: foreign_a,
            content_hash: &HASH,
            kind: "thumb",
            params_version: 1,
            blob: blob_b,
        },
    )
    .await;

    // Assert
    let error = duplicate.expect_err("one job per key");
    assert_eq!(sqlstate(&error), UNIQUE_VIOLATION, "unique job key");
    assert_eq!(constraint(&error), "jobs_key", "unique job key");
    other_params.expect("a new params version is a new job");
    other_kind.expect("another kind is another job");
    first.expect("the same content, account a");
    second.expect("the same content, account b");
    let key_error = same_key.expect_err("one derived row per key");
    assert_eq!(sqlstate(&key_error), UNIQUE_VIOLATION, "derived key");
    assert_eq!(constraint(&key_error), "derived_pkey", "derived key");
    let blob_error = same_blob.expect_err("one derived row per blob");
    assert_eq!(sqlstate(&blob_error), UNIQUE_VIOLATION, "derived blob");
    assert_eq!(
        constraint(&blob_error),
        "derived_blob_id_key",
        "derived blob"
    );
    other_derived_kind.expect("another kind over another blob");
    assert_eq!(
        before_delete,
        ((3, 0), (1, 0)),
        "before the revision delete"
    );
    assert_eq!(after_delete, ((0, 3), (1, 0)), "after the revision delete");
    assert_eq!(
        lanes,
        [
            ("stills", "image".to_owned()),
            ("poster", "video".to_owned()),
            ("transcode", "video".to_owned())
        ],
        "generated lane"
    );
    assert_eq!(
        sqlstate(&lane_update.expect_err("generated column")),
        GENERATED_COLUMN_WRITE,
        "a lane cannot be written"
    );
    for (case, error) in [
        (
            "foreign revision",
            foreign_revision.expect_err("foreign revision"),
        ),
        ("foreign blob", foreign_blob.expect_err("foreign blob")),
    ] {
        assert!(
            FOREIGN_KEY_REFUSALS.contains(&sqlstate(&error).as_str()),
            "{case}: {error}"
        );
    }
    conn.close().await.expect("close owner connection");
    fixture.finish().await;
}
