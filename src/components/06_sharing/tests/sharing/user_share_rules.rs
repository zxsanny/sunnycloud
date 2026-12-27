//! What holds for shares between users whatever calls the service (AZ-4666; AC-86): the lock a write takes on its share,
//! row-level security and the account erase.

use std::time::Duration;

use contracts::{
    AccountLifecycleHook, ShareGuard, ShareGuardError, ShareRole, SharedScope, UserShareError,
    UserShareService,
};
use sc_db::{DbError, DbTx, RunError, Scope};
use sqlx::Connection;
use sunnycloud_sharing::{PgShareGuard, PgShareLifecycle};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::sharing::user_share_support::World;

const WAITING_FOR_A_LOCK: &str = "SELECT count(*) FROM pg_stat_activity \
    WHERE datname = current_database() AND wait_event_type = 'Lock'";
const POLL: Duration = Duration::from_millis(10);
const POLL_LIMIT: u32 = 500;

/// Returns once `expected` sessions wait for a lock. Only a superuser sees what another role's session waits for.
async fn until_waiting(world: &World, expected: i64) {
    let mut admin = world.harness.db.admin().await;
    let mut waiting = 0i64;
    for _ in 0..POLL_LIMIT {
        waiting = sqlx::query_scalar(WAITING_FOR_A_LOCK)
            .fetch_one(&mut admin)
            .await
            .expect("read pg_stat_activity");
        if waiting >= expected {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    admin.close().await.expect("close the admin connection");
    assert!(
        waiting >= expected,
        "{waiting} of {expected} sessions wait for a lock"
    );
}

async fn write(world: &World, scope: &SharedScope) -> Result<(), RunError<ShareGuardError>> {
    let owner = Scope::Account(world.owner.account);
    let hold = async |tx: &mut DbTx| PgShareGuard.hold_for_write(tx, scope).await;
    world.harness.api.run(owner, hold).await
}

/// One write of the member runs and a second one waits for it, then the owner calls. The first write goes on only when
/// both others wait for it. Returns what the second write got, which came before the owner's call.
async fn write_before(
    world: &World,
    scope: &SharedScope,
    owner_call: impl Future<Output = Result<(), UserShareError>>,
) -> Result<(), RunError<ShareGuardError>> {
    let (held, is_held) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let owner = Scope::Account(world.owner.account);
    let first = world.harness.api.run(owner, async |tx| {
        PgShareGuard.hold_for_write(tx, scope).await?;
        held.send(()).expect("report the first write");
        released.await.expect("wait for the release");
        Ok::<_, ShareGuardError>(())
    });
    let second = async {
        is_held.await.expect("the first write holds the share");
        write(world, scope).await
    };
    let owner_call = async {
        until_waiting(world, 1).await;
        owner_call.await
    };
    let letting_go = async {
        until_waiting(world, 2).await;
        release.send(()).expect("release the first write");
    };
    let (first, owner_call, second, ()) = tokio::join!(first, owner_call, second, letting_go);
    first.expect("the write that runs is not cut");
    owner_call.expect("the owner's call");
    second
}

#[tokio::test]
async fn the_owners_call_stops_the_writes_that_wait_and_returns_after_the_one_that_runs() {
    // Arrange
    let world = World::new().await;
    let (owner, member, folder) = (world.owner.account, world.member, world.folder);
    world.grant(folder, member, ShareRole::Editor).await;
    let scope = world.scope().await;
    let shares = &world.shares;

    // Act
    let lowered = async {
        let grant = shares.grant(owner, folder, member, ShareRole::Viewer);
        grant.await.map(drop)
    };
    let after_the_change = write_before(&world, &scope, lowered).await;
    world.grant(folder, member, ShareRole::Editor).await;
    let after_the_return = write(&world, &scope).await;
    let after_the_end = write_before(&world, &scope, shares.end(owner, folder, member)).await;

    // Assert
    assert!(
        matches!(
            after_the_change,
            Err(RunError::Closure(ShareGuardError::ReadOnly))
        ),
        "{after_the_change:?}"
    );
    after_the_return.expect("an editor writes again");
    assert!(
        matches!(
            after_the_end,
            Err(RunError::Closure(ShareGuardError::Ended))
        ),
        "{after_the_end:?}"
    );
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
