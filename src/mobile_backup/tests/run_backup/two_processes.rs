//! AC-78 (component part): two processes with their own checkpoint over one fixture, mutex bypassed, produce one
//! server file per asset. The real-server leg is the blackbox tier (IT-17-3).

use std::collections::BTreeSet;

use mobile_backup::Trigger;
use uuid::Uuid;

use crate::run_backup::support::Rig;

const BLOCK_PLUS_ONE: usize = 2 * 1024 * 1024 + 1;

async fn back_up_together(case: &str, first: &Rig, second: &Rig) {
    let (a, b) = tokio::join!(
        first.run(Trigger::AppOpen),
        second.run(Trigger::MediaChange)
    );
    assert_eq!(a, mobile_backup::BackupOutcome::Completed, "case {case}");
    assert_eq!(b, mobile_backup::BackupOutcome::Completed, "case {case}");
}

fn assert_one_file_per_asset(case: &str, first: &Rig, second: &Rig, assets: usize) {
    let server = first.server.state();
    let names: BTreeSet<&String> = server.files.values().map(|file| &file.name).collect();
    assert_eq!(
        server.files.len(),
        assets,
        "case {case}: one file per asset"
    );
    assert_eq!(
        names.len(),
        assets,
        "case {case}: no duplicate or conflict-copy name"
    );
    assert_eq!(
        first.db.keys(),
        second.db.keys(),
        "case {case}: both processes derive the same client_key per asset"
    );
    assert_eq!(first.db.keys().len(), assets, "case {case}");
    assert_eq!(first.db.count("uploaded"), assets, "case {case}");
    assert_eq!(second.db.count("uploaded"), assets, "case {case}");
}

fn assert_commit_ids_random_and_stored(case: &str, first: &Rig, second: &Rig) {
    let keys: BTreeSet<Uuid> = first.db.keys().values().copied().collect();
    let mut seen = BTreeSet::new();
    for rig in [first, second] {
        for commit in &rig.api.record().commits {
            assert_eq!(commit.commit_id.get_version_num(), 7, "case {case}");
            assert!(
                !keys.contains(&commit.commit_id),
                "case {case}: a batch id equals an asset key"
            );
            assert!(
                commit.stored_before_staging,
                "case {case}: the batch record was not stored before staging"
            );
            assert!(
                seen.insert(commit.commit_id),
                "case {case}: two batches share a commit id"
            );
        }
    }
    assert!(!seen.is_empty(), "case {case}");
}

/// Case label, asset count, size of asset `id` in bytes.
type Case = (&'static str, i64, fn(usize) -> usize);

#[tokio::test]
async fn two_processes_over_100_and_over_300_assets_leave_exactly_one_server_file_per_asset() {
    // Arrange
    let cases: [Case; 2] = [
        ("100 assets", 100, |id| 1024 + id),
        ("300 assets of 1 KiB to 1 MiB", 300, |id| {
            1024 + (id * 3499) % (1024 * 1024 - 1024)
        }),
    ];

    for (case, assets, size_of) in cases {
        let first = Rig::new(8, 50);
        let second = first.second_process();
        for id in 1..=assets {
            first.source.add(id, size_of(id as usize));
        }

        // Act
        back_up_together(case, &first, &second).await;

        // Assert
        assert_one_file_per_asset(case, &first, &second, assets as usize);
        assert_commit_ids_random_and_stored(case, &first, &second);
    }
}

#[tokio::test]
async fn two_processes_over_block_path_assets_get_one_file_and_the_slower_one_nothing_to_send() {
    // Arrange
    let first = Rig::new(8, 50);
    let second = first.second_process();
    for id in 1..=10 {
        first.source.add(id, BLOCK_PLUS_ONE);
    }

    // Act
    back_up_together("block-path assets", &first, &second).await;

    // Assert
    assert_one_file_per_asset("block-path assets", &first, &second, 10);
    let server = first.server.state();
    assert_eq!((server.published, server.nothing_to_send), (10, 10));
}
