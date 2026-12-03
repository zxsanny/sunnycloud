//! PT-07-1 (AZ-3824 AC-1, AC-1 of the product): over the DS-29 volume of 500 accounts, a page of
//! `AdminService::list_users` is two data statements, the accounts page (01 `IdentityAccounts`) and the usage of
//! its ids (07a `PgQuotaAdmin`). The statements of each of the 25 pages are counted from sqlx's statement events
//! (`sc_testdb::statements`, the shared capture of the same events 07a's `views_statement_repo` counts): the scope
//! and transaction statements of `sc_db` are left out. The load run (four callers, connections, timings) was
//! removed with the perf tier (owner decision 2026-12-03); every page's content is asserted by `user_list.rs`.

use contracts::{AdminService, Page};
use sc_testdb::statements::StatementLog;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::support::harness::{START, admin_actor};
use crate::support::seed;
use crate::support::world::World;

/// DS-29: 500 registered accounts.
const ACCOUNTS: usize = 500;
const PAGE: u32 = 20;
const STATEMENTS_PER_CALL: usize = 2;

/// 500 accounts, oldest first: the first two admins, every tenth disabled, every seventh with a limit; each with
/// its ledger row.
async fn seed_500(conn: &mut PgConnection) {
    for position in 0..ACCOUNTS {
        let id = Uuid::new_v4();
        let (role, state) = match position {
            0 | 1 => ("admin", "active"),
            p if p % 10 == 9 => ("user", "disabled"),
            _ => ("user", "active"),
        };
        let created = START.as_unix_micros() + i64::try_from(position).expect("fits");
        seed::account(
            conn,
            id,
            &format!("Person {position}"),
            role,
            state,
            created,
        )
        .await;
        let used = i64::try_from(position).expect("fits") * 1000;
        let limit = (position % 7 == 0).then_some(1 << 30);
        seed::quota(conn, id, limit, used, 0).await;
    }
}

async fn seeded_world() -> World {
    let world = World::new().await;
    let mut conn = world.fixture().await;
    seed_500(&mut conn).await;
    conn.close().await.expect("close the fixture connection");
    world
}

fn page_at(index: usize) -> Page {
    Page {
        offset: u64::try_from(index * PAGE as usize).expect("fits"),
        limit: PAGE,
    }
}

/// Each of the 25 pages is two data statements: one accounts page (01) and one usage lookup of its ids (07a).
#[tokio::test]
async fn pt_07_1_each_page_of_20_runs_two_data_statements() {
    // Arrange
    let world = seeded_world().await;
    let actor = admin_actor(Uuid::new_v4());
    let log = StatementLog::install();
    let mut per_call = Vec::new();

    // Act
    for index in 0..ACCOUNTS / PAGE as usize {
        let page = world
            .admin
            .list_users(&actor, page_at(index))
            .await
            .expect("list a page")
            .items;
        per_call.push((page.len(), log.take_data_statements()));
    }

    // Assert
    let wrong: Vec<_> = per_call
        .iter()
        .enumerate()
        .filter(|(_, (rows, statements))| {
            *rows != PAGE as usize || statements.len() != STATEMENTS_PER_CALL
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    world.finish().await;
}
