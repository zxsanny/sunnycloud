//! The world of the `SharedTree` tests (AZ-4667): the owner's tree, a share of one folder, and `PgSharedTree` over
//! the real reader, mutations and 06's guard.
//!
//! ```text
//! root/ private/ secret.txt
//!       outer/ shared/ a.txt (replaced once)  m-vault/ key (encrypted)  old/ (deleted) lost.txt  sub/ b.txt
//! ```

use std::sync::Arc;

use contracts::{
    EntryResult, PublishEntry, PublishResult, ShareRole, SharedScope, TreeCommit, VaultRoots,
};
use sc_db::Scope;
use sunnycloud_sharing::PgShareGuard;
use sunnycloud_testkit::{envelope, sealed_name};
use sunnycloud_tree::PgSharedTree;
use uuid::Uuid;

use crate::tree::mutation_support::Tree;
use crate::tree::publish_support::{actor, existing, new_file};
use crate::tree::reader_support::{publish_file, reader};
use crate::tree::revision_support::device_meta;

pub struct World {
    pub tree: Tree,
    pub shared: PgSharedTree,
    /// The member's share of the folder `shared`, as an editor.
    pub scope: SharedScope,
    pub private: Uuid,
    pub secret: Uuid,
    pub secret_revision: Uuid,
    pub outer: Uuid,
    pub top: Uuid,
    pub a: Uuid,
    pub a_old_revision: Uuid,
    pub a_revision: Uuid,
    pub sub: Uuid,
    pub b: Uuid,
    pub vault: Uuid,
    pub vault_file: Uuid,
    pub vault_revision: Uuid,
    pub deleted: Uuid,
    pub lost: Uuid,
    /// Another account's root and file.
    pub foreign_root: Uuid,
    pub foreign_file: Uuid,
}

impl World {
    pub async fn new() -> World {
        let tree = Tree::new().await;
        let owner = tree.account;
        let private = make(&tree, tree.root, "private").await;
        let (secret, secret_revision, _) = publish_file(&tree, owner, private, "secret.txt").await;
        let outer = make(&tree, tree.root, "outer").await;
        let top = make(&tree, outer, "shared").await;
        let (a, a_old_revision) = with_meta(&tree, new_file(top, "a.txt", blob(&tree).await)).await;
        let edit = existing(a, Some(a_old_revision), blob(&tree).await);
        let (_, a_revision) = with_meta(&tree, edit).await;
        let sub = make(&tree, top, "sub").await;
        let (b, _, _) = publish_file(&tree, owner, sub, "b.txt").await;
        let vault = make(&tree, top, "m-vault").await;
        make_vault(&tree, vault).await;
        let mut key = new_file(vault, &sealed_name("key"), blob(&tree).await);
        key.revision.client_meta = Some(envelope('k'));
        key.vault = true;
        let (vault_file, vault_revision) = publish(&tree, key).await;
        let deleted = make(&tree, top, "old").await;
        let (lost, _, _) = publish_file(&tree, owner, deleted, "lost.txt").await;
        tree.service
            .delete_node(owner, deleted, None)
            .await
            .expect("delete old");
        let (member, _) = tree.add_account().await;
        let (other, foreign_root) = tree.add_account().await;
        let (foreign_file, _, _) = publish_file(&tree, other, foreign_root, "f.txt").await;
        let scope = share(&tree, top, member, ShareRole::Editor).await;
        let shared = PgSharedTree::new(
            Arc::new(reader(&tree, 1000)),
            tree.service.clone(),
            Arc::new(PgShareGuard),
        );
        World {
            tree,
            shared,
            scope,
            private,
            secret,
            secret_revision,
            outer,
            top,
            a,
            a_old_revision,
            a_revision,
            sub,
            b,
            vault,
            vault_file,
            vault_revision,
            deleted,
            lost,
            foreign_root,
            foreign_file,
        }
    }

    /// Every node the share does not reach, with a random id last.
    pub fn outside(&self) -> Vec<(&'static str, Uuid)> {
        vec![
            ("the root", self.tree.root),
            ("the parent of the shared folder", self.outer),
            ("a private folder", self.private),
            ("a private file", self.secret),
            ("the vault", self.vault),
            ("a file in the vault", self.vault_file),
            ("a deleted folder", self.deleted),
            ("a file in a deleted folder", self.lost),
            ("another account's root", self.foreign_root),
            ("another account's file", self.foreign_file),
            ("a random id", Uuid::new_v4()),
        ]
    }

    pub async fn rows(&self) -> String {
        self.tree.rows_of(self.tree.account).await
    }

    pub async fn finish(self) {
        let World { tree, shared, .. } = self;
        drop(shared);
        tree.finish().await;
    }
}

/// A `node_shares` row of `node` for `member`, and the scope that 06 opens from it.
pub async fn share(tree: &Tree, node: Uuid, member: Uuid, role: ShareRole) -> SharedScope {
    let id = Uuid::new_v4();
    let code = match role {
        ShareRole::Viewer => "viewer",
        ShareRole::Editor => "editor",
    };
    tree.exec(&format!(
        "INSERT INTO node_shares (id, account_id, node_id, member_id, role, created_at) \
         VALUES ('{id}', '{}', '{node}', '{member}', '{code}', 'epoch'::timestamptz)",
        tree.account
    ))
    .await;
    SharedScope::from_share(id, tree.account, member, node, role)
}

pub async fn make(tree: &Tree, parent: Uuid, name: &str) -> Uuid {
    tree.service
        .create_folder(tree.account, parent, name)
        .await
        .expect("create folder")
        .id
}

async fn blob(tree: &Tree) -> Uuid {
    tree.blobs(1).await[0]
}

async fn with_meta(tree: &Tree, mut entry: PublishEntry) -> (Uuid, Uuid) {
    entry.revision.client_meta = Some(device_meta("laptop"));
    publish(tree, entry).await
}

/// One published entry of the owner: its node and revision.
async fn publish(tree: &Tree, entry: PublishEntry) -> (Uuid, Uuid) {
    let result = tree
        .service
        .publish(
            actor(tree.account),
            vec![entry],
            Vec::new(),
            sc_testdb::START,
        )
        .await
        .expect("publish");
    let PublishResult::Published(entries) = result else {
        panic!("unexpected replay: {result:?}");
    };
    match entries.as_slice() {
        [
            EntryResult::Published {
                node_id,
                revision_id,
                ..
            },
        ] => (*node_id, *revision_id),
        other => panic!("one published entry expected: {other:?}"),
    }
}

/// Makes the empty folder the root of a vault, as 20's `create_vault` does.
pub async fn make_vault(tree: &Tree, folder: Uuid) {
    let (account, vault) = (tree.account, Uuid::new_v4());
    tree.fixture
        .api
        .run(Scope::Account(account), async |tx| {
            sqlx::query(
                "INSERT INTO vaults (id, account_id, root_node_id, header, created_at, updated_at) \
                 VALUES ($1, $2, $3, '\\x01'::bytea, 'epoch'::timestamptz, 'epoch'::timestamptz)",
            )
            .bind(vault)
            .bind(account)
            .bind(folder)
            .execute(tx.conn())
            .await
            .map_err(|error| error.to_string())?;
            tree.service
                .claim_root(tx, account, folder, vault)
                .await
                .map_err(|error| error.to_string())
        })
        .await
        .expect("make the folder a vault");
}
