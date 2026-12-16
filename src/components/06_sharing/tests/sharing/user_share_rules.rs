//! What holds for shares between users whatever calls the service (AZ-4666; AC-86): the lock a write takes on its share,
//! row-level security and the account erase.

use std::time::Duration;

use contracts::{
    AccountLifecycleHook, ShareGuard, ShareGuardError, ShareRole, SharedScope, UserShareService,
};
use sc_db::{DbError, RunError, Scope};
use sqlx::Connection;
use sunnycloud_sharing::{PgShareGuard, PgShareLifecycle};
use uuid::Uuid;

use crate::user_share_support::World;

const WAITING_ON_A_ROW: &str = "SELECT count(*) FROM pg_stat_activity \
    WHERE datname = current_database() AND wait_event_type = 'Lock'";
const POLL: Duration = Duration::from_millis(10);
const POLL_LIMIT: u32 = 500;

#[tokio::test]
async fn an_end_waits_for_the_write_that_holds_the_share_and_a_later_write_is_refused() {
    // Arrange
    let world = World::new().await;
    let (owner, member, folder) = (world.owner.account, world.member, world.folder);
    world.grant(folder, member, ShareRole::Editor).await;
    let scope = world.scope().await;
    let api = world.harness.api.clone();
    let hold = async |scope: &SharedScope| {
        api.run(Scope::Account(owner), async |tx| {
            PgShareGuard.hold_for_write(tx, scope).await
        })
        .await
    };
    let mut writer = world.harness.fixture_conn().await;
    // Only a superuser sees what another role's session waits for.
    let mut admin = world.harness.db.admin().await;
    let mut held = writer.begin().await.expect("begin the write");
    // The row lock of `hold_for_write`, kept open by the test.
    sqlx::query("SELECT role FROM node_shares WHERE id = $1 FOR SHARE")
        .bind(scope.share_id())
        .execute(&mut *held)
        .await
        .expect("hold the share");

    // Act
    let other_writer = hold(&scope).await;
    let shares = &world.shares;
    let ended = async { shares.end(owner, folder, member).await };
    let (ended, rows_while_held) = tokio::join!(ended, async {
        let mut waiting = 0i64;
        for _ in 0..POLL_LIMIT {
            waiting = sqlx::query_scalar(WAITING_ON_A_ROW)
                .fetch_one(&mut admin)
                .await
                .expect("read pg_stat_activity");
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(POLL).await;
        }
        assert!(waiting > 0, "the end did not wait for the write");
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM node_shares")
            .fetch_one(&mut admin)
            .await
            .expect("count shares");
        held.commit().await.expect("commit the write");
        rows
    });
    let after_the_end = hold(&scope).await;
    world.grant(folder, member, ShareRole::Editor).await;
    let editor = world.scope().await;
    world.grant(folder, member, ShareRole::Viewer).await;
    let after_the_change = hold(&editor).await;

    // Assert
    other_writer.expect("two writes hold the share at once");
    ended.expect("the end succeeds after the write");
    assert_eq!(rows_while_held, 1);
    assert!(
        matches!(
            after_the_end,
            Err(RunError::Closure(ShareGuardError::Ended))
        ),
        "{after_the_end:?}"
    );
    assert!(
        matches!(
            after_the_change,
            Err(RunError::Closure(ShareGuardError::ReadOnly))
        ),
        "{after_the_change:?}"
    );
    writer.close().await.expect("close the writer");
    admin.close().await.expect("close the admin connection");
    drop(api);
    world.finish().await;
}

#[tokio::test]
async fn the_database_lets_a_member_see_and_end_the_share_but_not_create_or_raise_one() {
    // Arrange
    let mut world = World::new().await;
    let (owner, member, folder) = (world.owner.account, world.member, world.folder);
    world.grant(folder, member, ShareRole::Viewer).await;
    let api = world.harness.api.clone();
    let count = async |account: Uuid| {
        api.run(Scope::Account(account), async |tx| {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM node_shares")
                .fetch_one(tx.conn())
                .await
        })
        .await
        .expect("count shares")
    };

    // Act
    let seen = [
        count(owner).await,
        count(member).await,
        count(world.other).await,
    ];
    let raised = api
        .run(Scope::Account(member), async |tx| {
            sqlx::query("UPDATE node_shares SET role = 'editor'")
                .execute(tx.conn())
                .await
        })
        .await
        .expect("an update that sees no row")
        .rows_affected();
    let created = api
        .run(Scope::Account(member), async |tx| {
            sqlx::query(
                "INSERT INTO node_shares (id, account_id, node_id, member_id, role, created_at) \
                 VALUES ($1, $2, $3, $4, 'editor', 'epoch'::timestamptz)",
            )
            .bind(Uuid::new_v4())
            .bind(owner)
            .bind(world.owner.root)
            .bind(member)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)
        })
        .await;

    // Assert
    assert_eq!(seen, [1, 1, 0]);
    assert_eq!(raised, 0);
    assert!(
        matches!(&created, Err(RunError::Closure(DbError::Other(text))) if text.starts_with("SQLSTATE 42501")),
        "{created:?}"
    );
    assert_eq!(world.rows().await, [(folder, member, "viewer".to_owned())]);
    drop(api);
    world.finish().await;
}

#[tokio::test]
async fn erasing_an_account_removes_the_shares_it_gave_and_received_only() {
    // Arrange
    let mut world = World::new().await;
    let (root, member, other) = (world.owner.root, world.member, world.other);
    let second = world.owner.folder(root, "second").await;
    world.grant(world.folder, member, ShareRole::Viewer).await;
    world.grant(second, member, ShareRole::Viewer).await;
    world.grant(second, other, ShareRole::Viewer).await;
    let hook = PgShareLifecycle::new(world.harness.api.clone());

    // Act
    let mut of_the_member = Vec::new();
    for _ in 0..2 {
        let progress = hook.erase_batch(member, 1).await.expect("erase the member");
        of_the_member.push(progress.remaining);
    }
    let left = world.rows().await;
    let of_the_owner = hook
        .erase_batch(world.owner.account, 50)
        .await
        .expect("erase the owner")
        .remaining;

    // Assert
    assert_eq!(of_the_member, [1, 0]);
    assert_eq!(left, [(second, other, "viewer".to_owned())]);
    assert_eq!(of_the_owner, 0);
    assert!(world.rows().await.is_empty());
    drop(hook);
    world.finish().await;
}
