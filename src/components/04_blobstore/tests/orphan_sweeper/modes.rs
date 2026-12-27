//! AC-1 and AC-2: what each mode does with 100 files with rows, 20 old orphans and 10 young ones. One volume, one
//! mode after the other: off does nothing; report finds the old orphans and deletes nothing; delete removes only the
//! old orphans; a second delete run finds nothing more; a file is kept whatever the state of its row.

use sunnycloud_blobstore::OrphanStats;

use crate::orphan_sweeper::rows::START;
use crate::orphan_sweeper::support::{AGE, Scene, Volume};

#[tokio::test]
async fn off_report_and_delete_modes_act_on_one_volume_as_specified_and_a_file_is_kept_whatever_its_row_state()
 {
    // Arrange
    let scene = Scene::new().await;
    let volume = Volume::build(&scene, START).await;
    let off = scene.sweeper("off", AGE);
    let report = scene.sweeper("report", AGE);
    let delete = scene.sweeper("delete", AGE);
    let states = ["uploading", "committed", "gc_pending"];
    let mut stateful = Vec::new();
    for (n, state) in (0u32..).zip(states) {
        let id = crate::orphan_sweeper::support::blob_id(9, n);
        scene.insert_rows(&[id], state).await;
        scene.file_aged(id, START, 100 * AGE);
        stateful.push(id);
    }

    // Act
    let off_stats = Scene::run(&off, START).await;
    let off_all_exist = scene.all_exist(&volume.everything());
    let report_stats = Scene::run(&report, START).await;
    let report_all_exist = scene.all_exist(&volume.everything());
    let delete_stats = Scene::run(&delete, START).await;
    let delete_old_gone = scene.none_exist(&volume.old);
    let delete_young_exist = scene.all_exist(&volume.young);
    let delete_rowed_exist = scene.all_exist(&volume.rowed);
    let stateful_exist = scene.all_exist(&stateful);
    let second_stats = Scene::run(&delete, START).await;
    let second_young_exist = scene.all_exist(&volume.young);

    // Assert
    assert_eq!(off_stats, OrphanStats::default(), "off mode does nothing");
    assert!(off_all_exist, "off mode does nothing");
    assert_eq!(
        report_stats,
        OrphanStats {
            found: 20,
            removed: 0,
            stale_stages: 0
        },
        "report mode finds the old orphans and deletes nothing"
    );
    assert!(
        report_all_exist,
        "report mode finds the old orphans and deletes nothing"
    );
    assert_eq!(
        delete_stats,
        OrphanStats {
            found: 20,
            removed: 20,
            stale_stages: 0
        },
        "delete mode removes only the old orphans, none of the files with a row in any state"
    );
    assert!(delete_old_gone, "delete mode removes only the old orphans");
    assert!(
        delete_young_exist,
        "delete mode removes only the old orphans"
    );
    assert!(
        delete_rowed_exist,
        "delete mode removes only the old orphans"
    );
    assert_eq!(
        second_stats,
        OrphanStats::default(),
        "a second delete run finds nothing more"
    );
    assert!(second_young_exist, "a second delete run finds nothing more");
    assert!(
        stateful_exist,
        "a file is kept whatever the state of its row"
    );
    drop((off, report, delete));
    scene.finish().await;
}
