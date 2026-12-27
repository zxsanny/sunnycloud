//! The world of the tests of shares between users (AZ-4666): an owner with a folder and two other accounts, Mia and
//! Noa, over the real tree (02) and the real accounts (01).

use std::sync::Arc;

use contracts::{ReceivedShare, ShareRole, SharedScope, UserShareService};
use sunnycloud_identity::IdentityAccounts;
use sunnycloud_sharing::{PgShareGuard, PgUserShareService};
use sunnycloud_tree::{PgSharedTree, PgTreeReader};
use uuid::Uuid;

use crate::sharing::content_support::Owner;
use crate::sharing::harness::{Harness, account};

pub struct World {
    pub harness: Harness,
    pub owner: Owner,
    pub shares: PgUserShareService,
    pub member: Uuid,
    pub other: Uuid,
    pub folder: Uuid,
}

impl World {
    pub async fn new() -> World {
        let harness = Harness::new().await;
        let mut owner = Owner::new(&harness).await;
        let folder = owner.folder(owner.root, "holiday").await;
        let (member, other) = (Uuid::new_v4(), Uuid::new_v4());
        for (id, name) in [(member, "Mia"), (other, "Noa")] {
            account(owner.probe(), id).await;
            sqlx::query("UPDATE accounts SET display_name = $2 WHERE id = $1")
                .bind(id)
                .bind(name)
                .execute(owner.probe())
                .await
                .expect("name the account");
        }
        let accounts = Arc::new(IdentityAccounts::new(
            harness.api.clone(),
            harness.clock.clone(),
        ));
        let reader = Arc::new(PgTreeReader::new(harness.api.clone(), &harness.tree_config));
        let shared_tree =
            PgSharedTree::new(reader.clone(), owner.tree.clone(), Arc::new(PgShareGuard));
        let shares = PgUserShareService::new(
            harness.api.clone(),
            harness.clock.clone(),
            accounts.clone(),
            accounts,
            reader,
            Arc::new(shared_tree),
            harness.audit_writer(),
        );
        World {
            harness,
            owner,
            shares,
            member,
            other,
            folder,
        }
    }

    pub async fn grant(&self, node: Uuid, member: Uuid, role: ShareRole) {
        self.shares
            .grant(self.owner.account, node, member, role)
            .await
            .expect("grant");
    }

    pub async fn received(&self) -> Vec<ReceivedShare> {
        self.shares.received(self.member).await.expect("received")
    }

    /// The scope of the member's newest share.
    pub async fn scope(&self) -> SharedScope {
        let share_id = self.received().await[0].share_id;
        self.shares
            .open(self.member, share_id)
            .await
            .expect("open the share")
    }

    pub async fn set_state(&mut self, account: Uuid, state: &str) {
        sqlx::query("UPDATE accounts SET state = $2 WHERE id = $1")
            .bind(account)
            .bind(state)
            .execute(self.owner.probe())
            .await
            .expect("set the account state");
    }

    pub async fn rows(&mut self) -> Vec<(Uuid, Uuid, String)> {
        sqlx::query_as("SELECT node_id, member_id, role FROM node_shares ORDER BY created_at, id")
            .fetch_all(self.owner.probe())
            .await
            .expect("read node_shares")
    }

    pub async fn finish(self) {
        let World {
            harness,
            owner,
            shares,
            ..
        } = self;
        drop(shares);
        owner.finish().await;
        harness.finish().await;
    }
}
