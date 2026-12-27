//! AZ-4662: under a vault root the server takes only what has the form of an encrypted entry, through the real 02, 03
//! and 20. A file under a readable name or without its envelope, a folder and a new name are refused and change
//! nothing; encrypted entries, and the copies and restores that the server names itself, work as before.

use std::sync::Arc;

use contracts::{
    BatchEntry, BatchEntryResult, EntryError, NodeOrPath, TreeRestore, TreeServiceError,
};
use sc_names::is_sealed_name;
use sunnycloud_blobstore::BlobRegistry;
use sunnycloud_testkit::{envelope, sealed_name, sealed_name_v1};
use sunnycloud_tree::PgTreeRestore;
use uuid::Uuid;

use crate::tree::real_ports::jpeg;
use crate::tree::real_support::Real;
use crate::tree::restore_support::RETENTION;
use crate::tree::support::START;

impl Real {
    async fn batch_entry(
        &self,
        parent: Uuid,
        name: &str,
        data: &[u8],
        base: Option<Uuid>,
        client_meta: Option<&str>,
    ) -> BatchEntry {
        BatchEntry {
            staged_key: self.stage(data).await,
            parent_id: parent,
            name: name.to_owned(),
            base_revision: base,
            client_mtime: None,
            client_meta: client_meta.map(str::to_owned),
            import_hint: false,
        }
    }

    async fn name_of(&self, node: Uuid) -> String {
        let mut admin = self.fixture.db.admin().await;
        let name = sqlx::query_scalar("SELECT name FROM nodes WHERE id = $1")
            .bind(node)
            .fetch_one(&mut admin)
            .await
            .expect("read name");
        crate::tree::mutation_support::close(admin).await;
        name
    }
}

#[tokio::test]
async fn a_batch_commits_the_encrypted_entry_and_refuses_each_readable_one_alone() {
    // Arrange
    let real = Real::new().await;
    let root = real.make_folder(real.root, "Vault").await;
    real.create_vault(root).await;
    let meta = envelope('a');
    let old = real
        .commit_to(root, &sealed_name("old"), &jpeg("old"), None, Some(&meta))
        .await;
    let revisions = real.count("SELECT count(*) FROM revisions").await;
    let base = Some(old.revision_id);
    let mut entries = Vec::new();
    for (name, base, meta) in [
        ("photo.jpg".to_owned(), None, Some(meta.as_str())),
        (sealed_name("bare"), None, None),
        (sealed_name("camera"), None, Some(r#"{"device":"phone"}"#)),
        (sealed_name("old"), base, None),
        (sealed_name("new"), None, Some(meta.as_str())),
        (sealed_name_v1("new"), None, Some(meta.as_str())),
    ] {
        let data = jpeg(&format!("{name} {meta:?}"));
        entries.push(real.batch_entry(root, &name, &data, base, meta).await);
    }

    // Act
    let result = real
        .commit_batch(Uuid::new_v4(), entries)
        .await
        .expect("commit batch");

    // Assert
    for (index, entry) in result.per_entry.iter().enumerate() {
        assert_eq!(
            matches!(entry, BatchEntryResult::Committed(_)),
            index >= 4,
            "{index}: {entry:?}"
        );
        assert!(
            index >= 4 || *entry == BatchEntryResult::Failed(EntryError::VaultEntryNotEncrypted),
            "{index}: {entry:?}"
        );
    }
    let children = format!("SELECT count(*) FROM nodes WHERE parent_id = '{root}'");
    assert_eq!(real.count(&children).await, 3, "old and both new ones");
    let now = real.count("SELECT count(*) FROM revisions").await;
    assert_eq!(now, revisions + 2);
    real.finish().await;
}

#[tokio::test]
async fn a_readable_folder_or_new_name_is_refused_and_the_vault_root_is_renamed_as_before() {
    // Arrange
    let real = Real::new().await;
    let root = real.make_folder(real.root, "Vault").await;
    real.create_vault(root).await;
    let folder = real.make_folder(root, &sealed_name("folder")).await;
    let rows = real.rows().await;

    // Act
    let made = real
        .service
        .create_folder(real.account, root, "Taxes")
        .await;
    let renamed = real
        .service
        .update_node(real.account, folder, Some("Taxes"), None)
        .await;
    let after = real.rows().await;
    let vault_root = real
        .service
        .update_node(real.account, root, Some("Safe"), None)
        .await;

    // Assert
    for refused in [made, renamed] {
        assert!(
            matches!(refused, Err(TreeServiceError::VaultEntryNotEncrypted)),
            "{refused:?}"
        );
    }
    assert_eq!(after, rows, "nothing changed");
    assert_eq!(vault_root.expect("rename the vault root").name, "Safe");
    real.finish().await;
}

/// The long form is for the entries of a vault: every other name, the vault's own too, has at most 255 bytes.
#[tokio::test]
async fn a_name_in_the_long_form_is_refused_outside_a_vault() {
    // Arrange
    let real = Real::new().await;
    let vault = real.make_folder(real.root, "Vault").await;
    real.create_vault(vault).await;
    let plain = real.make_folder(real.root, "Plain").await;
    let long = sealed_name("long");
    let entry = real
        .batch_entry(plain, &long, &jpeg("long"), None, None)
        .await;
    let rows = real.rows().await;

    // Act
    let made = real.service.create_folder(real.account, plain, &long).await;
    let mut refused = vec![made];
    for node in [plain, vault] {
        let renamed = real
            .service
            .update_node(real.account, node, Some(&long), None)
            .await;
        refused.push(renamed);
    }
    let after = real.rows().await;
    let nodes = real.count("SELECT count(*) FROM nodes").await;
    let uploaded = real.commit_batch(Uuid::new_v4(), vec![entry]).await;

    // Assert
    for refused in refused {
        assert!(
            matches!(refused, Err(TreeServiceError::NameInvalid(_))),
            "{refused:?}"
        );
    }
    let uploaded = uploaded.expect("commit batch").per_entry;
    assert_eq!(
        uploaded,
        [BatchEntryResult::Failed(EntryError::InvalidName)]
    );
    assert_eq!(after, rows, "nothing changed");
    assert_eq!(real.count("SELECT count(*) FROM nodes").await, nodes);
    real.finish().await;
}

#[tokio::test]
async fn an_encrypted_file_is_copied_on_conflict_moved_renamed_and_restored() {
    // Arrange
    let real = Real::new().await;
    let root = real.make_folder(real.root, "Vault").await;
    let vault = real.create_vault(root).await;
    let folder = real.make_folder(root, &sealed_name("folder")).await;
    let (name, meta) = (sealed_name("file"), envelope('a'));
    // The operator's way back for a file of a vault: the trash does not list it.
    let path = format!("Vault/{name}");
    let first = real
        .commit_to(root, &name, &jpeg("one"), None, Some(&meta))
        .await;
    let base = Some(first.revision_id);
    real.commit_to(root, &name, &jpeg("two"), base, Some(&meta))
        .await;
    let registry = BlobRegistry::new(
        &crate::tree::lifecycle_support::config(&real.dir.join("volume")),
        sc_testdb::clock_at_start(),
    )
    .expect("registry");
    let restore = PgTreeRestore::new(
        real.service.clone(),
        Arc::new(registry),
        RETENTION,
        Arc::new(sunnycloud_sharing::PgShareGuard),
    );

    // Act
    let conflicted = real
        .commit_to(root, &name, &jpeg("three"), base, Some(&meta))
        .await;
    let copy = conflicted.conflict_copy.expect("a conflict copy");
    let copy_name = real.name_of(copy).await;
    let moved = real
        .service
        .update_node(real.account, copy, Some(&copy_name), Some(folder))
        .await;
    let renamed = real
        .service
        .update_node(real.account, copy, Some(&sealed_name("renamed")), None)
        .await;
    real.service
        .delete_node(real.account, first.node_id, None)
        .await
        .expect("delete");
    let restored = restore
        .restore_revision(real.account, NodeOrPath::Path(path.clone()), START)
        .await;
    let by_path = real
        .service
        .resolve_path_with_state(real.account, &path)
        .await;

    // Assert
    assert!(copy_name.starts_with(&name) && is_sealed_name(&copy_name));
    assert_eq!(moved.expect("move the copy").parent_id, Some(folder));
    assert_eq!(
        renamed.expect("rename the copy").name,
        sealed_name("renamed")
    );
    restored.expect("restore the deleted file");
    assert_eq!(by_path.expect("the path").0, first.node_id);
    for node in [first.node_id, copy] {
        assert!(is_sealed_name(&real.name_of(node).await));
        assert_eq!(real.vault_of(node).await, Some(vault));
    }
    drop(restore);
    real.finish().await;
}
