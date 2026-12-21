//! AZ-4733: with no installation default, accounts without a limit of their own share the free space of the volume.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use contracts::{Fault, QuotaAdminError, QuotaLedger, QuotaLedgerError, QuotaView, SharedSpace};
use sc_db::Db;
use sunnycloud_quota::{PgQuotaAdmin, PgQuotaLedger, QuotaConfig};
use support::{GIB, Harness, admin, in_tx, initialized};
use uuid::Uuid;

const SHARED: QuotaConfig = QuotaConfig {
    default_quota_bytes: None,
    sign_up_quota_bytes: 5 * GIB,
};

/// A volume whose free bytes the test sets.
struct Volume(AtomicI64);

#[contracts::async_trait]
impl SharedSpace for Volume {
    fn limit_bytes(&self) -> Option<i64> {
        None
    }

    async fn free_bytes(&self) -> Result<i64, Fault> {
        Ok(self.0.load(Ordering::SeqCst))
    }
}

fn shared_admin(db: &Db, free: i64) -> (PgQuotaAdmin, Arc<Volume>) {
    let volume = Arc::new(Volume(AtomicI64::new(free)));
    let space = Arc::clone(&volume) as Arc<dyn SharedSpace>;
    (
        PgQuotaAdmin::new(db.clone(), SHARED).with_shared_space(space),
        volume,
    )
}

async fn reserve(harness: &Harness, id: Uuid, bytes: i64) -> Result<(), QuotaLedgerError> {
    in_tx(&harness.api, id, async |tx| {
        PgQuotaLedger::new(SHARED)
            .reserve(tx, id, bytes)
            .await
            .map(drop)
    })
    .await
}

#[tokio::test]
async fn people_without_a_limit_see_the_same_free_space_and_it_follows_the_disk() {
    // Arrange
    let harness = Harness::new().await;
    let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
    initialized(&harness, 0, first, None, 3 * GIB, GIB).await;
    initialized(&harness, 0, second, None, 0, 0).await;
    let (quota, volume) = shared_admin(&harness.api, 1400 * GIB);

    // Act
    let mine = quota.view(first).await.unwrap();
    let all = quota.views(&[first, second]).await.unwrap();
    volume.0.store(2 * GIB, Ordering::SeqCst);
    let later = quota.view(first).await.unwrap();

    // Assert
    let expected = QuotaView {
        limit_bytes: None,
        effective_limit: 1404 * GIB,
        used: 3 * GIB,
        reserved: GIB,
        shared_free: Some(1400 * GIB),
    };
    assert_eq!(mine, expected);
    assert_eq!(all[&first], expected);
    assert_eq!(all[&second].shared_free, Some(1400 * GIB));
    assert_eq!(later.shared_free, Some(2 * GIB));
    assert_eq!(later.effective_limit, 6 * GIB);
    harness.finish().await;
}

#[tokio::test]
async fn an_own_limit_still_holds_and_only_people_without_one_are_left_to_the_disk() {
    // Arrange
    let harness = Harness::new().await;
    let (limited, free) = (Uuid::new_v4(), Uuid::new_v4());
    initialized(&harness, 0, limited, Some(5 * GIB), 0, 0).await;
    initialized(&harness, 0, free, None, 0, 0).await;
    let (quota, _) = shared_admin(&harness.api, 1400 * GIB);

    // Act
    let view = quota.view(limited).await.unwrap();
    let over = reserve(&harness, limited, 5 * GIB + 1).await;
    let large = reserve(&harness, free, 400 * GIB).await;

    // Assert
    assert_eq!(view.effective_limit, 5 * GIB);
    assert_eq!(view.shared_free, None);
    assert!(matches!(
        over,
        Err(QuotaLedgerError::QuotaExceeded { limit, .. }) if limit == 5 * GIB
    ));
    assert!(large.is_ok());
    harness.finish().await;
}

#[tokio::test]
async fn an_installation_default_shares_nothing_and_a_missing_space_is_a_failure() {
    // Arrange
    let harness = Harness::new().await;
    let id = Uuid::new_v4();
    initialized(&harness, 0, id, None, 0, 0).await;

    // Act
    let default = admin(&harness.api, GIB).shared_free_bytes().await;
    let unwired = PgQuotaAdmin::new(harness.api.clone(), SHARED)
        .view(id)
        .await;

    // Assert
    assert_eq!(default.unwrap(), None);
    assert!(matches!(unwired, Err(QuotaAdminError::Unexpected(_))));
    harness.finish().await;
}
