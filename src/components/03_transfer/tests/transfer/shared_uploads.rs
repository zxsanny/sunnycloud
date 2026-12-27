//! AZ-4670 (AC-84 to AC-87): uploads of members into a shared folder. Each person has uploads, staged files and
//! commit ids of their own; a save stays inside the share, and an ended share stops it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use contracts::{
    BatchEntryResult, CommitServiceError, EntryError, ShareGuard, ShareGuardError, ShareRole,
    SharedScope, SharedUploads, StartUpload, UploadError, UploadService, async_trait,
};
use sc_db::DbTx;
use sunnycloud_sharing::PgShareGuard;
use sunnycloud_transfer::TransferConfig;
use sunnycloud_tree::PgTreeService;
use uuid::Uuid;

use crate::transfer::batch_support::{StagedFile, batch, committed, entry};
use crate::transfer::commit_support::{commit_request, file_hash};
use crate::transfer::put_support::content;
use crate::transfer::shared_support::{Shared, share, uploads_of};
use crate::transfer::start_support::{MIB, request, started, transfer_config};

fn staged(key: Uuid, name: &str) -> StagedFile {
    StagedFile {
        key,
        name: name.to_owned(),
        data: name.as_bytes().to_vec(),
    }
}

fn hash_of(data: &[u8]) -> Vec<u8> {
    file_hash(data).as_bytes().to_vec()
}

#[tokio::test]
async fn people_who_use_the_same_key_never_meet_in_one_upload() {
    // Arrange
    let mut world = Shared::new().await;
    let (mia, noah, owner) = (world.mia, world.noah, world.rig.account);
    let mias = world
        .upload(&mia, "x.bin", "same-key", b"from mia".to_vec(), None)
        .await;
    let noahs = world
        .upload(&noah, "x.bin", "same-key", b"from noah".to_vec(), None)
        .await;
    let own = world
        .rig
        .upload_bytes("x.bin", "same-key", b"own".to_vec())
        .await;

    // Act: the others try Mia's upload, then again when only its row is left to tell whose it is.
    let mut refused = Vec::new();
    for _ in 0..2 {
        refused.push(world.uploads.get_upload(&noah, mias.id).await.map(drop));
        refused.push(world.put(&noah, &mias, 0).await.map(drop));
        refused.push(world.uploads.abort_upload(&noah, mias.id).await);
        let service: &dyn UploadService = world.rig.service.as_ref();
        refused.push(service.get_upload(owner, mias.id).await.map(drop));
        refused.push(service.abort_upload(owner, mias.id).await);
        world.restart();
    }
    let commit = commit_request(&mias, world.folder, "x.bin", None);
    let commit_of_noah = world.commit(&noah, commit.clone()).await;
    let again = request(world.folder, "x.bin", 8, "same-key");
    let resumed = started(world.start(&mia, again).await);
    world.send_all(&mia, &mias).await;
    let saved = world.commit(&mia, commit).await.expect("Mia's commit");

    // Assert
    assert!(mias.id != noahs.id && mias.id != own.id && noahs.id != own.id);
    for result in refused {
        assert!(
            matches!(result, Err(UploadError::UploadNotFound)),
            "{result:?}"
        );
    }
    assert!(
        matches!(commit_of_noah, Err(CommitServiceError::UploadNotFound)),
        "{commit_of_noah:?}"
    );
    assert_eq!(resumed.upload_id, mias.id);
    assert_eq!(
        world.current(saved.node_id).await,
        (hash_of(b"from mia"), Some(world.folder), Some(mia.member()))
    );
    world.finish().await;
}

#[tokio::test]
async fn people_who_use_the_same_commit_id_each_get_their_own_result() {
    // Arrange
    let world = Shared::new().await;
    let (key, commit_id) = (Uuid::new_v4(), Uuid::new_v4());
    let (mias, noahs, own) = (
        staged(key, "mia.txt"),
        staged(key, "noah.txt"),
        staged(key, "own.txt"),
    );
    world.stage(&world.mia, &mias).await.expect("Mia's file");
    world.stage(&world.noah, &noahs).await.expect("Noah's file");
    world.rig.stage_for(world.rig.account, &own).await;
    let request = |file| batch(commit_id, vec![entry(file, world.folder)]);
    let only_mias = staged(Uuid::new_v4(), "only-mia.txt");
    world.stage(&world.mia, &only_mias).await.expect("staged");

    // Act
    let taken = batch(Uuid::new_v4(), vec![entry(&only_mias, world.folder)]);
    let taken = world.commit_batch(&world.noah, taken).await;
    let of_mia = world.commit_batch(&world.mia, request(&mias)).await;
    let of_noah = world.commit_batch(&world.noah, request(&noahs)).await;
    let of_owner = world.rig.commit_batch(request(&own)).await;
    let repeated = world.commit_batch(&world.mia, request(&mias)).await;

    // Assert
    let of_mia = of_mia.expect("Mia's batch");
    for (result, name) in [
        (&of_mia, "mia.txt"),
        (&of_noah.expect("Noah's batch"), "noah.txt"),
        (&of_owner.expect("the owner's batch"), "own.txt"),
    ] {
        let node = committed(&result.per_entry[0]).node_id;
        assert_eq!(world.rig.node_row(node).await.0, name);
        assert_eq!(world.current(node).await.0, hash_of(name.as_bytes()));
    }
    assert_eq!(repeated.expect("repeat"), of_mia);
    let taken = &taken.expect("Noah's batch").per_entry[0];
    assert!(
        matches!(taken, BatchEntryResult::Failed(EntryError::UploadNotFound)),
        "{taken:?}"
    );
    world.finish().await;
}

#[tokio::test]
async fn a_file_moved_out_during_an_upload_is_saved_as_a_new_file_in_the_share() {
    // Arrange
    let world = Shared::new().await;
    let base = Some(world.file.revision_id);
    let upload = world
        .upload(&world.mia, "f.txt", "edit", b"second".to_vec(), base)
        .await;
    world.send_all(&world.mia, &upload).await;
    move_out(&world, world.rig.commit.tree()).await;

    // Act
    let saved = world
        .commit(
            &world.mia,
            commit_request(&upload, world.folder, "f.txt", base),
        )
        .await
        .expect("saved");

    // Assert
    assert_saved_beside(&world, saved.node_id).await;
    world.finish().await;
}

#[tokio::test]
async fn a_file_moved_out_during_the_commit_is_saved_as_a_new_file_in_the_share() {
    // Arrange
    let world = Shared::new().await;
    let base = Some(world.file.revision_id);
    let upload = world
        .upload(&world.mia, "f.txt", "edit", b"second".to_vec(), base)
        .await;
    world.send_all(&world.mia, &upload).await;
    let guard = MovesFirst {
        tree: world.rig.commit.tree_service(),
        owner: world.rig.account,
        file: world.file.node_id,
        to: world.private,
        moved: AtomicBool::new(false),
    };
    let uploads = uploads_of(&world.rig, Arc::new(guard));

    // Act
    let saved = uploads
        .commit_upload(
            &world.mia,
            "Mia",
            commit_request(&upload, world.folder, "f.txt", base),
        )
        .await
        .expect("saved");

    // Assert
    assert_saved_beside(&world, saved.node_id).await;
    drop(uploads);
    world.finish().await;
}

/// The owner moves `f.txt` out of the share just before a commit holds the share.
struct MovesFirst {
    tree: Arc<PgTreeService>,
    owner: Uuid,
    file: Uuid,
    to: Uuid,
    moved: AtomicBool,
}

#[async_trait]
impl ShareGuard for MovesFirst {
    async fn hold_for_write(
        &self,
        tx: &mut DbTx,
        scope: &SharedScope,
    ) -> Result<(), ShareGuardError> {
        if !self.moved.swap(true, Ordering::SeqCst) {
            self.tree
                .update_node(self.owner, self.file, None, Some(self.to))
                .await
                .expect("the owner moves the file");
        }
        PgShareGuard.hold_for_write(tx, scope).await
    }
}

async fn move_out(world: &Shared, tree: &PgTreeService) {
    tree.update_node(
        world.rig.account,
        world.file.node_id,
        None,
        Some(world.private),
    )
    .await
    .expect("the owner moves the file");
}

/// The member's content is a new file in the shared folder, and the moved file has its old content.
async fn assert_saved_beside(world: &Shared, saved: Uuid) {
    assert_ne!(saved, world.file.node_id);
    assert_eq!(
        world.current(saved).await,
        (
            hash_of(b"second"),
            Some(world.folder),
            Some(world.mia.member())
        )
    );
    assert_eq!(
        world.current(world.file.node_id).await,
        (hash_of(b"first"), Some(world.private), None)
    );
}

#[tokio::test]
async fn a_shared_single_file_takes_new_content_and_no_other_file() {
    // Arrange: the member does not know the folder of the file.
    let world = Shared::new().await;
    let scope = share(&world.rig, world.file.node_id, ShareRole::Editor).await;
    let unknown = Uuid::new_v4();
    let start = |base, key| StartUpload {
        base_revision: base,
        ..request(unknown, "f.txt", 6, key)
    };
    let base = Some(world.file.revision_id);

    // Act
    let id = started(world.start(&scope, start(base, "edit")).await).upload_id;
    let upload = crate::transfer::put_support::Upload {
        id,
        blob: world.rig.blob_of(id).await,
        data: b"second".to_vec(),
    };
    world.send_all(&scope, &upload).await;
    let saved = world
        .commit(&scope, commit_request(&upload, unknown, "f.txt", base))
        .await
        .expect("saved");
    let other = world.start(&scope, start(None, "new")).await;

    // Assert
    assert_eq!(saved.node_id, world.file.node_id);
    assert_eq!(
        world.current(saved.node_id).await,
        (hash_of(b"second"), Some(world.folder), Some(scope.member()))
    );
    assert!(
        matches!(other, Err(UploadError::ParentNotFound)),
        "{other:?}"
    );
    world.finish().await;
}

#[tokio::test]
async fn a_save_after_a_conflict_on_a_shared_single_file_goes_to_that_file() {
    // Arrange: the member saves, then the owner saves over the version before that.
    let world = Shared::new().await;
    let (file, old) = (world.file.node_id, world.file.revision_id);
    let scope = share(&world.rig, file, ShareRole::Editor).await;
    let unknown = Uuid::new_v4();
    let save = async |key: &'static str, data: &[u8], base| {
        let start = StartUpload {
            base_revision: Some(base),
            ..request(unknown, "f.txt", data.len().try_into().expect("size"), key)
        };
        let id = started(world.start(&scope, start).await).upload_id;
        let upload = crate::transfer::put_support::Upload {
            id,
            blob: world.rig.blob_of(id).await,
            data: data.to_vec(),
        };
        world.send_all(&scope, &upload).await;
        world
            .commit(
                &scope,
                commit_request(&upload, unknown, "f.txt", Some(base)),
            )
            .await
            .expect("saved")
    };
    let mine = save("one", b"member", old).await;
    let upload = world
        .rig
        .upload_bytes("f.txt", "owner-2", b"owner".to_vec())
        .await;
    world.rig.send_all(&upload).await;
    let theirs = world
        .rig
        .commit(commit_request(&upload, world.folder, "f.txt", Some(old)))
        .await
        .expect("the owner's save");

    // Act
    let again = save("two", b"member again", mine.revision_id).await;

    // Assert
    assert_eq!((again.node_id, again.conflict_copy), (file, Some(file)));
    assert_eq!(world.current(file).await.0, hash_of(b"member again"));
    let first_copy = theirs.conflict_copy.expect("a copy of the member's save");
    assert_eq!(world.current(first_copy).await.0, hash_of(b"member"));
    let kept = format!(
        "SELECT count(*) FROM nodes WHERE parent_id = '{}' AND id NOT IN ('{file}', '{first_copy}') \
         AND current_revision_id = '{}'",
        world.folder, theirs.revision_id
    );
    assert_eq!(world.rig.count(&kept).await, 1, "the owner's save is kept");
    world.finish().await;
}

/// The errors of every call that writes for `scope`, as they leave 03. `block` is one not sent before: a repeated block
/// is acknowledged from memory and writes nothing.
async fn every_write(
    world: &Shared,
    scope: &SharedScope,
    work: &UnderWay,
    block: u32,
) -> Vec<String> {
    let mut answers = Vec::new();
    let mut note = |call: &str, error: Option<String>| {
        answers.push(format!("{call}: {}", error.unwrap_or("ok".to_owned())));
    };
    let start = request(world.folder, "late.bin", MIB, "late");
    note(
        "start",
        world.start(scope, start).await.err().map(|e| e.to_string()),
    );
    let late = staged(Uuid::new_v4(), "late.txt");
    note(
        "stage",
        world.stage(scope, &late).await.err().map(|e| e.to_string()),
    );
    note(
        "block",
        world
            .put(scope, &work.open, block)
            .await
            .err()
            .map(|e| e.to_string()),
    );
    let commit = commit_request(&work.sent, world.folder, "sent.txt", None);
    note(
        "commit",
        world
            .commit(scope, commit)
            .await
            .err()
            .map(|e| e.to_string()),
    );
    let entries = vec![entry(&work.staged, world.folder)];
    note(
        "batch",
        world
            .commit_batch(scope, batch(Uuid::new_v4(), entries))
            .await
            .err()
            .map(|e| e.to_string()),
    );
    note(
        "abort",
        world
            .uploads
            .abort_upload(scope, work.sent.id)
            .await
            .err()
            .map(|e| e.to_string()),
    );
    answers
}

/// What Mia started: an upload with only its first block sent, one sent in full, and a staged file.
struct UnderWay {
    open: crate::transfer::put_support::Upload,
    sent: crate::transfer::put_support::Upload,
    staged: StagedFile,
}

#[tokio::test]
async fn a_share_that_ends_or_turns_to_view_only_stops_the_uploads_under_way() {
    // Arrange: every block saves the progress, so every block asks for the share.
    let world = Shared::with_config(TransferConfig {
        checkpoint_bytes: 1,
        ..transfer_config()
    })
    .await;
    let mia = world.mia;
    let open = world
        .upload(&mia, "big.bin", "big", content(1, 9 * MIB as usize), None)
        .await;
    world.put(&mia, &open, 0).await.expect("first block");
    let sent = world
        .upload(&mia, "sent.txt", "sent", b"sent".to_vec(), None)
        .await;
    world.send_all(&mia, &sent).await;
    let work = UnderWay {
        open,
        sent,
        staged: staged(Uuid::new_v4(), "staged.txt"),
    };
    world.stage(&mia, &work.staged).await.expect("staged");
    let state = async || {
        (
            world.rig.nodes_of(world.rig.account).await,
            world.rig.reserved().await,
            world.rig.sessions().await,
        )
    };
    let before = state().await;
    let share_row = |sql: &str| sql.replace("$share", &mia.share_id().to_string());
    let viewer = share_row("UPDATE node_shares SET role = 'viewer' WHERE id = '$share'");
    let editor = share_row("UPDATE node_shares SET role = 'editor' WHERE id = '$share'");
    let account = |state: &str| {
        format!(
            "UPDATE accounts SET state = '{state}' WHERE id = '{}'",
            world.rig.account
        )
    };
    let opened_as_viewer = SharedScope::from_share(
        mia.share_id(),
        mia.owner(),
        mia.member(),
        mia.top(),
        ShareRole::Viewer,
    );

    // Act
    let as_viewer = every_write(&world, &opened_as_viewer, &work, 1).await;
    world.rig.exec(&viewer).await;
    let turned_viewer = every_write(&world, &mia, &work, 2).await;
    world.rig.exec(&editor).await;
    world.rig.exec(&account("deleting")).await;
    let owner_leaving = every_write(&world, &mia, &work, 3).await;
    world.rig.exec(&account("active")).await;
    world.end(&mia).await;
    let ended = every_write(&world, &mia, &work, 4).await;

    // Assert
    let all = |answer: &str| {
        ["start", "stage", "block", "commit", "batch", "abort"]
            .map(|call| format!("{call}: {answer}"))
            .to_vec()
    };
    assert_eq!(as_viewer, all("forbidden"));
    assert_eq!(turned_viewer, all("forbidden"));
    assert_eq!(owner_leaving, all("not found"));
    assert_eq!(ended, all("not found"));
    assert_eq!(state().await, before);
    world.finish().await;
}
