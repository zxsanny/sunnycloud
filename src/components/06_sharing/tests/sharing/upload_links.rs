//! Upload links (AZ-4787, ADR-027) over the real tree: which folders take one, that an upload link and a download link
//! never open each other's routes, that every dead one answers alike, how long its password grant lasts, and that a
//! folder with a live one cannot become a vault.

use std::time::Duration;

use contracts::{
    NodeShares, PublicShareError, PublicShareService, ShareError, ShareOpen, ShareService,
};
use sc_clock::Clock;
use sc_db::Scope;
use sunnycloud_sharing::PgShareGuard;
use sunnycloud_testkit::sealed_name;
use uuid::Uuid;

use crate::content_support::Owner;
use crate::harness::Harness;
use crate::visitor_support::{HOUR, PASSWORD, VISITOR};

const LIMIT: i64 = 10 << 30;
const DAY: Duration = Duration::from_secs(24 * 3600);

#[tokio::test]
async fn only_a_live_plain_folder_of_the_owner_takes_an_upload_link() {
    // Arrange
    let harness = Harness::new().await;
    let mut owner = Owner::new(&harness).await;
    let stranger = Owner::new(&harness).await;
    let inbox = owner.folder(owner.root, "inbox").await;
    let file = owner.new_file(&harness, owner.root, "f.txt").await;
    let vault = owner.folder(owner.root, "Vault").await;
    owner.make_vault(&harness, vault).await;
    let in_vault = owner.folder(vault, &sealed_name("inner")).await;
    let deleted = owner.folder(owner.root, "old").await;
    let under_deleted = owner.folder(deleted, "older").await;
    owner.delete(deleted).await;
    let foreign = stranger.folder(stranger.root, "theirs").await;
    let shares = harness.shares();
    let create = async |node: Uuid, limit: i64| {
        shares
            .create(owner.account, node, None, None, Some(limit))
            .await
    };

    // Act
    let made = create(inbox, LIMIT).await.expect("a link on a folder");
    let mut unfit = Vec::new();
    for node in [file.node, owner.root, vault, in_vault] {
        unfit.push(create(node, LIMIT).await);
    }
    let mut gone = Vec::new();
    for node in [deleted, under_deleted, foreign, Uuid::new_v4()] {
        gone.push(create(node, LIMIT).await);
    }
    let no_room = [create(inbox, 0).await, create(inbox, -1).await];
    let listed = shares.list(owner.account, None).await.expect("list");

    // Assert
    for refused in unfit {
        assert!(
            matches!(refused, Err(ShareError::TargetNotShareable)),
            "{refused:?}"
        );
    }
    for refused in gone {
        assert!(
            matches!(refused, Err(ShareError::TargetNotFound)),
            "{refused:?}"
        );
    }
    for refused in no_room {
        assert!(
            matches!(refused, Err(ShareError::UploadLimitOutOfRange)),
            "{refused:?}"
        );
    }
    let [only] = listed.as_slice() else {
        panic!("one link, got {listed:?}");
    };
    let upload = only.upload.expect("an upload link");
    assert_eq!((only.id, only.node_id), (made.id, inbox));
    assert_eq!(
        (
            upload.limit_bytes,
            upload.received_bytes,
            upload.received_files
        ),
        (LIMIT, 0, 0)
    );
    drop(shares);
    stranger.finish().await;
    owner.finish().await;
    harness.finish().await;
}

#[tokio::test]
async fn an_upload_link_opens_no_download_and_every_dead_one_is_not_found() {
    // Arrange
    let harness = Harness::new().await;
    let owner = Owner::new(&harness).await;
    let shares = harness.shares();
    let mut links = Vec::new();
    for name in ["open", "revoked", "deleted", "expired"] {
        let folder = owner.folder(owner.root, name).await;
        let ttl = if name == "expired" { HOUR } else { DAY };
        let link = shares
            .create(owner.account, folder, Some(ttl), None, Some(LIMIT))
            .await
            .expect("create link");
        links.push((folder, link));
    }

    // Act
    shares
        .revoke(owner.account, links[1].1.id)
        .await
        .expect("revoke");
    owner.delete(links[2].0).await;
    harness.clock.tick(HOUR);
    let mut answers = Vec::new();
    let mut downloads = Vec::new();
    for (_, link) in &links {
        answers.push(shares.open(&link.token, None, VISITOR).await.expect("open"));
        downloads.push(
            shares
                .authorize_content(&link.token, None, VISITOR, true)
                .await
                .map(|_| ()),
        );
        downloads.push(
            shares
                .authorize_derived(&link.token, None, VISITOR)
                .await
                .map(|_| ()),
        );
    }

    // Assert
    assert_eq!(
        answers[0],
        ShareOpen::Upload {
            name: "open".to_owned(),
            expires_at: links[0].1.expires_at,
            bytes_left: LIMIT,
        }
    );
    for answer in &answers[1..] {
        assert_eq!(*answer, ShareOpen::NotFound);
    }
    for download in downloads {
        assert!(
            matches!(download, Err(PublicShareError::NotFound)),
            "{download:?}"
        );
    }
    drop(shares);
    owner.finish().await;
    harness.finish().await;
}

#[tokio::test]
async fn the_password_of_an_upload_link_holds_for_a_day_but_never_longer_than_the_link() {
    // Arrange
    let harness = Harness::new().await;
    let owner = Owner::new(&harness).await;
    let folder = owner.folder(owner.root, "inbox").await;
    let shares = harness.shares();
    let mut links = Vec::new();
    for ttl in [7 * DAY, HOUR] {
        links.push(
            shares
                .create(
                    owner.account,
                    folder,
                    Some(ttl),
                    Some(PASSWORD),
                    Some(LIMIT),
                )
                .await
                .expect("create link"),
        );
    }
    let now = harness.clock.now_utc();

    // Act
    let locked = shares.open(&links[0].token, None, VISITOR).await;
    let long = shares
        .verify_password(&links[0].token, PASSWORD, VISITOR)
        .await
        .expect("grant");
    let short = shares
        .verify_password(&links[1].token, PASSWORD, VISITOR)
        .await
        .expect("grant");
    let opened = shares.open(&links[0].token, Some(&long), VISITOR).await;

    // Assert
    assert_eq!(locked.expect("open"), ShareOpen::PasswordRequired);
    assert_eq!(long.expires_at, now.checked_add(DAY).expect("in range"));
    assert_eq!(short.expires_at, links[1].expires_at);
    assert!(matches!(opened.expect("open"), ShareOpen::Upload { .. }));
    drop(shares);
    owner.finish().await;
    harness.finish().await;
}

#[tokio::test]
async fn a_folder_counts_as_shared_while_an_upload_link_on_it_is_live() {
    // Arrange
    let harness = Harness::new().await;
    let mut owner = Owner::new(&harness).await;
    let folder = owner.folder(owner.root, "inbox").await;
    let shares = harness.shares();
    let link = shares
        .create(owner.account, folder, None, None, Some(LIMIT))
        .await
        .expect("create link");
    // The guard compares with the database's own clock, which the test clock does not move.
    let expire = "UPDATE share_links SET expires_at = $2::timestamptz WHERE id = $1";
    let account = owner.account;
    let shared = async || {
        harness
            .api
            .run(Scope::Account(account), async |tx| {
                PgShareGuard.is_shared(tx, account, folder).await
            })
            .await
            .expect("ask")
    };

    // Act
    let mut seen = Vec::new();
    for at in ["infinity", "epoch", "infinity"] {
        sqlx::query(expire)
            .bind(link.id)
            .bind(at)
            .execute(owner.probe())
            .await
            .expect("move the expiry");
        seen.push(shared().await);
    }
    shares.revoke(account, link.id).await.expect("revoke");
    seen.push(shared().await);

    // Assert
    assert_eq!(seen, [true, false, true, false]);
    drop(shares);
    owner.finish().await;
    harness.finish().await;
}
