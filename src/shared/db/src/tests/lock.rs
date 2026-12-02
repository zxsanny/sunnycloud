//! AC-9: the account advisory lock serialises one account and no other.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::oneshot;
use uuid::Uuid;

use super::support::TestDb;
use crate::{Db, DbError, Scope};

type Log = Arc<Mutex<Vec<&'static str>>>;

/// Stops a wait that never ends (a lock that is never granted); it measures nothing.
const HANG_GUARD: Duration = Duration::from_secs(60);

/// Advisory lock requests of this database that are not granted; other suites' databases do not count.
const WAITING_ADVISORY: &str = "SELECT count(*) FROM pg_locks \
    WHERE locktype = 'advisory' AND NOT granted \
    AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";

fn note(log: &Log, event: &'static str) {
    log.lock().expect("log").push(event);
}

/// A first run that locks `first` and keeps its transaction open until released, and a second run that locks `second`.
struct Contention {
    log: Log,
    release: oneshot::Sender<()>,
    holder: tokio::task::JoinHandle<()>,
    waiter: tokio::task::JoinHandle<()>,
}

/// Returns once the first run holds its lock and the second run is started.
async fn contend(api: &Db, first: Uuid, second: Uuid) -> Contention {
    let log: Log = Arc::default();
    let (locked, wait_locked) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let holder = {
        let (api, log) = (api.clone(), log.clone());
        tokio::spawn(async move {
            api.run(Scope::Account(first), async |tx| {
                tx.advisory_lock_account(first).await?;
                note(&log, "first locked");
                locked.send(()).expect("signal");
                released.await.expect("released");
                note(&log, "first done");
                Ok::<_, DbError>(())
            })
            .await
            .expect("first run");
        })
    };
    wait_locked.await.expect("first lock taken");
    let waiter = {
        let (api, log) = (api.clone(), log.clone());
        tokio::spawn(async move {
            api.run(Scope::Account(second), async |tx| {
                tx.advisory_lock_account(second).await?;
                note(&log, "second locked");
                Ok::<_, DbError>(())
            })
            .await
            .expect("second run");
        })
    };
    Contention {
        log,
        release,
        holder,
        waiter,
    }
}

impl Contention {
    /// Releases the first run, waits for both and returns the event order.
    async fn finish(self) -> Vec<&'static str> {
        self.release.send(()).expect("the first run is waiting");
        tokio::time::timeout(HANG_GUARD, async {
            self.holder.await.expect("holder");
            self.waiter.await.expect("waiter");
        })
        .await
        .expect("both runs end once the first is released");
        self.log.lock().expect("log").clone()
    }

    /// Polls until `second locked` is in the log.
    async fn until_the_second_locks(&self) {
        let polled = async {
            while !self.log.lock().expect("log").contains(&"second locked") {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(HANG_GUARD, polled)
            .await
            .expect("the second run locked while the first still held its lock");
    }
}

/// Polls until a session of the database waits for an advisory lock: the second run is blocked by the first.
async fn until_a_lock_waits(db: &TestDb) {
    let mut admin = db.admin().await;
    let polled = async {
        loop {
            let waiting: i64 = sqlx::query_scalar(WAITING_ADVISORY)
                .fetch_one(&mut admin)
                .await
                .expect("count waiting locks");
            if waiting > 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::time::timeout(HANG_GUARD, polled)
        .await
        .expect("the second run never waited for the lock");
}

#[tokio::test]
async fn same_account_waits_for_the_first_commit() {
    let db = TestDb::empty().await;
    let api = db.api().await;
    let account = Uuid::new_v4();
    let contention = contend(&api, account, account).await;
    until_a_lock_waits(&db).await;

    let events = contention.finish().await;

    assert_eq!(events, ["first locked", "first done", "second locked"]);
    db.drop_db().await;
}

#[tokio::test]
async fn different_accounts_do_not_wait() {
    let db = TestDb::empty().await;
    let api = db.api().await;
    let contention = contend(&api, Uuid::new_v4(), Uuid::new_v4()).await;
    contention.until_the_second_locks().await;

    let events = contention.finish().await;

    assert_eq!(events, ["first locked", "second locked", "first done"]);
    db.drop_db().await;
}
