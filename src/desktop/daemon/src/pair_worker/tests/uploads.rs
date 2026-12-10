use sync_core::{BatchRecord, CheckpointStore, SyncError, UploadCheckpoint, UploadState};
use sync_core_proto::BatchEntry;
use uuid::Uuid;

use super::{LARGE, ROOT, SMALL, fixture, hash_of, set};
use crate::local_index::{EntryState, Problem};

#[tokio::test]
async fn size_picks_the_way_and_both_edits_go_on_their_base_revision() {
    // Arrange
    let fx = fixture();
    fx.synced_file("big", LARGE);
    fx.synced_file("small", SMALL);
    let checkpoint = UploadCheckpoint {
        session_id: None,
        block_hashes: Vec::new(),
        file_hash: None,
        commit_id: Uuid::from_u128(5),
        state: UploadState::Hashing,
    };
    fx.checkpoints().save("big", checkpoint).expect("save");

    // Act
    fx.fs.edit_file("big", b"a file above the limit, edited", 1);
    fx.fs.edit_file("small", b"edited", 1);
    fx.changes(&["big", "small"]).await;

    // Assert
    assert_eq!(fx.server.calls(), ["upload big", "stage small", "commit 1"]);
    assert_eq!(fx.server.names(), ["big", "small"], "no conflict copies");
    fx.assert_synced("big");
    fx.assert_synced("small");
    assert_eq!(fx.checkpoints().load("big").expect("load"), None);
    assert!(fx.checkpoints().load_batches().expect("load").is_empty());
}

#[tokio::test]
async fn every_file_is_sent_with_the_time_of_the_content_that_was_hashed() {
    // Arrange
    let fx = fixture();
    fx.fs.add_file("big", LARGE);
    fx.fs.add_file("small", SMALL);
    fx.fs.edit_file("big", LARGE, 1_793_956_272_123_456_789);
    fx.fs.edit_file("small", SMALL, -1);

    // Act
    fx.changes(&["big", "small"]).await;

    // Assert
    let time = |text: &str| Some(text.to_owned());
    assert_eq!(
        fx.server.file_times(),
        [
            ("big".to_owned(), time("2026-11-06T09:11:12.123456Z")),
            ("small".to_owned(), time("1969-12-31T23:59:59.999999Z")),
        ]
    );
}

#[tokio::test]
async fn after_a_conflict_the_next_edit_makes_no_second_copy() {
    for (first, second) in [
        (&b"here"[..], &b"here again"[..]),
        (
            &b"a large file edited here"[..],
            &b"a large file edited here again"[..],
        ),
    ] {
        // Arrange
        let fx = fixture();
        let node = fx.synced_file("doc", SMALL);
        fx.server.edit(node, b"elsewhere");

        // Act
        fx.fs.edit_file("doc", first, 1);
        fx.changes(&["doc"]).await;
        fx.assert_synced("doc");
        fx.fs.edit_file("doc", second, 2);
        fx.changes(&["doc"]).await;

        // Assert
        assert_eq!(fx.server.names(), ["doc", "doc (conflict)"]);
        assert_eq!(fx.entry("doc").expect("entry").node_id, Some(node));
        fx.assert_synced("doc");
    }
}

#[tokio::test]
async fn a_new_file_whose_name_is_taken_belongs_to_the_copy() {
    for data in [SMALL, LARGE] {
        // Arrange
        let fx = fixture();
        let (theirs, _) = fx.server.add_file(ROOT, "doc", b"elsewhere");
        fx.fs.add_file("doc", data);

        // Act
        fx.changes(&["doc"]).await;

        // Assert
        fx.assert_synced("doc");
        assert_ne!(fx.entry("doc").expect("entry").node_id, Some(theirs));
        assert_eq!(fx.server.names(), ["doc", "doc (conflict)"]);
    }
}

#[tokio::test]
async fn a_lost_answer_to_a_large_upload_makes_no_second_file() {
    // Arrange
    let fx = fixture();
    fx.fs.add_file("big", LARGE);
    fx.server.lose_answers(1);

    // Act
    let first = fx.try_changes(&["big"]).await;
    let dirty = fx.entry("big").expect("entry").state;
    fx.changes(&["big"]).await;

    // Assert
    assert!(first.is_err());
    assert_eq!(dirty, EntryState::Dirty);
    assert_eq!(fx.server.names(), ["big"]);
    fx.assert_synced("big");
}

#[tokio::test]
async fn a_batch_whose_answer_was_lost_is_sent_again_as_it_was_and_a_later_edit_goes_on_top() {
    // Arrange
    let fx = fixture();
    fx.fs.add_file("a", SMALL);
    fx.fs.add_file("b", SMALL);
    fx.server.lose_answers(1);
    fx.try_changes(&["a", "b"]).await.expect_err("answer lost");
    fx.server.calls();

    // Act: the file changed before the retry, which is about neither of them
    fx.fs.edit_file("b", b"edited", 3);
    fx.changes(&[]).await;

    // Assert
    assert_eq!(fx.server.calls(), ["stage b", "commit 1"]);
    assert_eq!(fx.server.names(), ["a", "b"], "no conflict copies");
    fx.assert_synced("a");
    fx.assert_synced("b");
    assert!(fx.checkpoints().load_batches().expect("load").is_empty());
}

#[tokio::test]
async fn a_batch_the_server_never_got_goes_into_a_new_one() {
    // Arrange: stopped between the batch record and the commit
    let fx = fixture();
    fx.fs.add_file("a", SMALL);
    fx.server.set_offline(true);
    fx.try_changes(&["a"]).await.expect_err("offline");
    let recorded = fx.checkpoints().load_batches().expect("load");
    fx.server.set_offline(false);

    // Act
    fx.changes(&[]).await;

    // Assert
    assert_eq!(recorded.len(), 1);
    assert_eq!(fx.server.calls(), ["commit 1", "stage a", "commit 1"]);
    fx.assert_synced("a");
}

#[tokio::test]
async fn a_batch_of_forgotten_files_does_not_stop_the_others() {
    // Arrange
    let fx = fixture();
    let record = BatchRecord {
        commit_id: Uuid::from_u128(9),
        entries: vec![BatchEntry {
            staged_key: Uuid::from_u128(10),
            parent: ROOT,
            name: "forgotten".into(),
            base_revision: None,
            file_hash: hash_of(SMALL).file_hash,
            client_mtime: None,
            client_meta: None,
            import_hint: None,
        }],
    };
    fx.checkpoints().save_batch(record).expect("save");
    fx.fs.add_file("a", SMALL);

    // Act
    fx.changes(&["a"]).await;

    // Assert
    assert_eq!(fx.server.names(), ["a"]);
    fx.assert_synced("a");
}

#[tokio::test]
async fn a_refusal_is_kept_on_the_file_and_goes_away_when_the_file_gets_through() {
    // Arrange
    let fx = fixture();
    fx.fs.add_file("big", LARGE);
    fx.fs.add_file("small", SMALL);
    fx.server.refuse(Some(SyncError::QuotaExceeded));
    fx.server.refuse_entry(Some("size_too_large"));

    // Act
    fx.changes(&["big", "small"]).await;
    let problem = |path| fx.entry(path).expect("entry").problem;
    let refused = (problem("big"), problem("small"));
    fx.server.refuse(None);
    fx.server.refuse_entry(None);
    fx.changes(&["big", "small"]).await;

    // Assert
    assert_eq!(
        refused,
        (Some(Problem::QuotaExceeded), Some(Problem::SizeTooLarge))
    );
    fx.assert_synced("big");
    fx.assert_synced("small");
}

#[tokio::test]
async fn what_the_server_lost_again_is_reported_for_another_look() {
    // Arrange
    let fx = fixture();
    fx.fs.add_file("a", SMALL);
    fx.server.refuse_entry(Some("upload_session_gone"));

    // Act
    let report = fx.try_changes(&["a"]).await.expect("changes");

    // Assert
    assert_eq!(report.again, set(&["a"]));
    let entry = fx.entry("a").expect("entry");
    assert_eq!((entry.state, entry.problem), (EntryState::Dirty, None));
}

#[tokio::test]
async fn a_file_edited_while_it_is_sent_stays_dirty_and_its_next_version_goes_on_top() {
    for data in [SMALL, LARGE] {
        // Arrange
        let fx = fixture();
        fx.fs.add_file("doc", data);
        let fs = fx.fs.clone();
        fx.server
            .during_commit(move || fs.edit_file("doc", b"edited", 4));

        // Act
        fx.changes(&["doc"]).await;
        let between = fx.entry("doc").expect("entry");
        fx.changes(&["doc"]).await;

        // Assert
        assert_eq!(between.state, EntryState::Dirty);
        assert_eq!(between.content_hash, Some(hash_of(data).file_hash));
        assert_eq!(fx.server.names(), ["doc"], "the base revision was right");
        fx.assert_synced("doc");
    }
}

#[tokio::test]
async fn a_refused_name_is_not_tried_again_until_the_file_changes() {
    // Arrange
    let fx = fixture();
    fx.fs.add_file("odd", SMALL);
    fx.fs.add_file("large", LARGE);
    fx.fs.add_dir("folder");
    fx.server.refuse(Some(SyncError::InvalidName));
    fx.server.refuse_entry(Some("invalid_name"));
    let paths = ["folder", "large", "odd"];
    fx.changes(&paths).await;
    let problems = paths.map(|path| fx.entry(path).expect("entry").problem);
    fx.server.calls();
    fx.server.refuse(None);
    fx.server.refuse_entry(None);

    // Act
    fx.changes(&paths).await;
    let unchanged = fx.server.calls();
    fx.fs.edit_file("odd", b"edited", 5);
    fx.fs.rename("large", "renamed");
    fx.changes(&["large", "odd", "renamed"]).await;

    // Assert
    assert_eq!(problems, [Some(Problem::InvalidName); 3]);
    assert_eq!(unchanged, Vec::<String>::new());
    assert_eq!(fx.server.names(), ["odd", "renamed"]);
    fx.assert_synced("odd");
}
