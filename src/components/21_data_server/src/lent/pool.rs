//! The space people without a limit share, with the disks of the lent computers (AZ-4751): a file may leave the main disk once
//! computers of two people hold it, so what they lend adds room. Uploads still land on the main disk and are admitted by its
//! own room.

use std::collections::HashMap;
use std::sync::Arc;

use contracts::{EpochAdmin, Fault, SharedSpace, async_trait};
use sc_clock::Clock;
use sc_db::{Db, RunError};
use uuid::Uuid;

use super::pool_repo::{self, Lent};

pub struct LentSharedSpace {
    db: Db,
    clock: Arc<dyn Clock>,
    epoch: Arc<dyn EpochAdmin>,
    main: Arc<dyn SharedSpace>,
}

impl LentSharedSpace {
    /// `main` is what the main disk still takes.
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        epoch: Arc<dyn EpochAdmin>,
        main: Arc<dyn SharedSpace>,
    ) -> Self {
        LentSharedSpace {
            db,
            clock,
            epoch,
            main,
        }
    }
}

#[async_trait]
impl SharedSpace for LentSharedSpace {
    async fn free_bytes(&self) -> Result<i64, Fault> {
        let main = self.main.free_bytes().await?;
        let epoch = self.epoch.marker_status().await?.db_epoch;
        let lent = pool_repo::lent(&self.db, epoch, self.clock.now_utc())
            .await
            .map_err(|error| match error {
                RunError::Closure(error) | RunError::Db(error) => error,
            })?;
        Ok(main.saturating_add(added(&lent)))
    }
}

/// What the lent computers add now: the room for two copies with two people, less the files that already left.
pub(crate) fn added(lent: &Lent) -> i64 {
    pool(&lent.computers).saturating_sub(lent.moved_out).max(0)
}

/// Bytes that fit twice, each time with two different people: half of everything, or what the others have beside the largest.
fn pool(computers: &[(Uuid, i64)]) -> i64 {
    // Wide sums: one computer that claims an absurd size must not change what the others add.
    let mut people: HashMap<Uuid, i128> = HashMap::new();
    for (owner, bytes) in computers {
        *people.entry(*owner).or_default() += i128::from(*bytes);
    }
    let sum: i128 = people.values().sum();
    let largest = people.values().copied().max().unwrap_or(0);
    i64::try_from((sum / 2).min(sum - largest)).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lent(computers: &[(u128, i64)], moved_out: i64) -> Lent {
        Lent {
            computers: computers
                .iter()
                .map(|(owner, bytes)| (Uuid::from_u128(*owner), *bytes))
                .collect(),
            moved_out,
            moved_files: 0,
        }
    }

    #[test]
    fn lent_disks_add_what_fits_with_two_people_less_what_left() {
        // Arrange
        let cases = [
            (lent(&[], 0), 0),
            (lent(&[(1, 100)], 0), 0),
            (lent(&[(1, 100), (1, 50)], 0), 0),
            (lent(&[(1, 100), (2, 40)], 0), 40),
            (lent(&[(1, 100), (2, 90), (3, 50)], 0), 120),
            (lent(&[(1, 60), (1, 60), (2, 50)], 0), 50),
            (lent(&[(1, 100), (2, 40)], 30), 10),
            (lent(&[(1, 100), (2, 40)], 70), 0),
            (lent(&[(1, i64::MAX), (2, 7)], 0), 7),
        ];

        // Act
        let sums = cases.each_ref().map(|(lent, _)| added(lent));

        // Assert
        assert_eq!(sums, cases.map(|(_, expected)| expected));
    }
}
