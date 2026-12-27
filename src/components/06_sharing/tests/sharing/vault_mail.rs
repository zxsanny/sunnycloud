//! The mail about a shared vault (AZ-4758): who is told, about what, how often, and that a share never depends on it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use contracts::{Fault, Mail, Mailer, ShareEmail, ShareRole, UserShareService, async_trait};
use sunnycloud_sharing::ShareMail;
use uuid::Uuid;

use crate::sharing::user_share_support::World;

const SITE: &str = "https://cloud.example.test/";

#[derive(Default)]
struct Outbox {
    sent: Mutex<Vec<Mail>>,
    down: AtomicBool,
}

#[async_trait]
impl Mailer for Outbox {
    async fn send(&self, mail: &Mail) -> Result<(), Fault> {
        if self.down.load(Ordering::Relaxed) {
            return Err("the mail server is down".into());
        }
        self.sent.lock().expect("outbox").push(mail.clone());
        Ok(())
    }
}

/// The world with a mail account and a vault named "Papers".
async fn mailing() -> (World, Arc<Outbox>, Uuid) {
    let mut world = World::new().await;
    let outbox = Arc::new(Outbox::default());
    let mail = ShareMail::new(outbox.clone(), world.harness.limiter.clone(), SITE);
    world.shares = world.shares.with_mail(Some(mail));
    let vault = world.owner.folder(world.owner.root, "Papers").await;
    world.owner.make_vault(&world.harness, vault).await;
    (world, outbox, vault)
}

/// An identity of `account` with this address, signed in with `day` days after the epoch.
async fn address(world: &mut World, account: Uuid, email: &str, verified: bool, day: i32) {
    sqlx::query(
        "INSERT INTO identities (id, account_id, provider, provider_user_id, email, email_verified, created_at, \
         last_login_at) VALUES ($1, $2, 'oidc', $3, $4, $5, 'epoch', 'epoch'::timestamptz + $6 * interval '1 day')",
    )
    .bind(Uuid::new_v4())
    .bind(account)
    .bind(Uuid::new_v4().to_string())
    .bind(email)
    .bind(verified)
    .bind(day)
    .execute(world.owner.probe())
    .await
    .expect("insert the identity");
}

async fn grant(world: &World, node: Uuid, member: Uuid, role: ShareRole) -> ShareEmail {
    world
        .shares
        .grant(world.owner.account, node, member, role)
        .await
        .expect("the share stands")
}

#[tokio::test]
async fn only_a_new_share_of_a_vault_is_told_and_to_the_address_of_the_last_sign_in() {
    // Arrange
    let (mut world, outbox, vault) = mailing().await;
    let (member, folder) = (world.member, world.folder);
    address(&mut world, member, "old@example.test", true, 1).await;
    address(&mut world, member, "mia@example.test", true, 2).await;
    address(&mut world, member, "unverified@example.test", false, 3).await;

    // Act
    let of_folder = grant(&world, folder, member, ShareRole::Viewer).await;
    let of_vault = grant(&world, vault, member, ShareRole::Viewer).await;
    let of_role_change = grant(&world, vault, member, ShareRole::Editor).await;

    // Assert
    assert_eq!(
        [of_folder, of_vault, of_role_change],
        [ShareEmail::NotDue, ShareEmail::Sent, ShareEmail::NotDue]
    );
    let sent = outbox.sent.lock().expect("outbox").clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "mia@example.test");
    let share = world
        .received()
        .await
        .into_iter()
        .find(|share| share.item.id == vault)
        .expect("the vault is shared");
    let link = format!(
        "https://cloud.example.test/shared/{}/vault\n",
        share.share_id
    );
    for part in ["Hello Mia,", "\"Papers\"", "You can view", link.as_str()] {
        assert!(sent[0].text.contains(part), "{part}: {}", sent[0].text);
    }
    world.finish().await;
}

#[tokio::test]
async fn a_share_stands_without_an_address_and_with_the_mail_server_down() {
    // Arrange
    let (mut world, outbox, vault) = mailing().await;
    let (member, other) = (world.member, world.other);
    address(&mut world, other, "noa@example.test", true, 1).await;
    outbox.down.store(true, Ordering::Relaxed);

    // Act
    let without_address = grant(&world, vault, member, ShareRole::Viewer).await;
    let refused = grant(&world, vault, other, ShareRole::Editor).await;

    // Assert
    assert_eq!(
        [without_address, refused],
        [ShareEmail::NotSent, ShareEmail::NotSent]
    );
    assert_eq!(world.rows().await.len(), 2);
    world.finish().await;
}

#[tokio::test]
async fn an_owner_who_shares_again_and_again_sends_at_most_twenty_mails_an_hour() {
    // Arrange
    let (mut world, outbox, vault) = mailing().await;
    let (owner, member) = (world.owner.account, world.member);
    address(&mut world, member, "mia@example.test", true, 1).await;

    // Act
    let mut last = ShareEmail::NotDue;
    for _ in 0..21 {
        last = grant(&world, vault, member, ShareRole::Viewer).await;
        world.shares.end(owner, vault, member).await.expect("end");
    }

    // Assert
    assert_eq!(last, ShareEmail::NotSent);
    assert_eq!(outbox.sent.lock().expect("outbox").len(), 20);
    world.finish().await;
}
