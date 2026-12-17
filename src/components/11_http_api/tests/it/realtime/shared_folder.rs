//! AZ-4674 (AC-89): a socket that follows a folder which somebody shares with its user. What changed in the folder is
//! 02's answer and scripted here; the rules about private files are tested there.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use contracts::{
    FolderChanges, FolderWatch, FolderWatchError, NodeKind, NodeState, NodeView, RevalidatorError,
    ShareRole, SharedScope, ThumbEvent, ThumbNotifier, ThumbState, ThumbWake, UserShareError,
};
use sc_clock::Timestamp;
use sc_ids::FileHash;
use sunnycloud_http_api::RealtimeLimits;
use uuid::Uuid;

use super::support::{Client, Realtime, TestThumbs, ping};
use crate::auth::support::{ADMIN_ACCOUNT, MEMBER_ACCOUNT};
use crate::harness::Script;

const OWNER: Uuid = ADMIN_ACCOUNT;
const SHARE: Uuid = Uuid::from_u128(0xF8);
const FOLDER: Uuid = Uuid::from_u128(0xF0);
const FILE: Uuid = Uuid::from_u128(0xF1);
const REVISION: Uuid = Uuid::from_u128(0xF2);
const PHOTO: FileHash = FileHash::from_bytes([7; 32]);

const SESSION: &str = "PrincipalRevalidator::revalidate";
const OPEN: &str = "UserShareService::open";
const WATCH: &str = "SharedTree::watch_folder";
const CHANGES: &str = "SharedTree::folder_changes";

fn frame(number: u8, parts: &[&[u8]]) -> Vec<u8> {
    [&[number], parts.concat().as_slice()].concat()
}

fn open_shared(folder: Uuid) -> Vec<u8> {
    frame(0x10, &[SHARE.as_bytes(), folder.as_bytes()])
}

fn opened(folder: Uuid) -> Vec<u8> {
    frame(0x30, &[folder.as_bytes()])
}

fn gone(folder: Uuid, node: Uuid, seq: u64) -> Vec<u8> {
    let seq = seq.to_le_bytes();
    frame(0x32, &[folder.as_bytes(), node.as_bytes(), &seq])
}

fn ended(reason: u8) -> Vec<u8> {
    frame(0x33, &[FOLDER.as_bytes(), &[reason]])
}

/// The session and the share still stand: the first two answers of every look.
fn share_stands(script: &Script) {
    let scope = SharedScope::from_share(SHARE, OWNER, MEMBER_ACCOUNT, FOLDER, ShareRole::Viewer);
    script.push(SESSION, Ok::<_, RevalidatorError>(true));
    script.push(OPEN, Ok::<_, UserShareError>(scope));
}

fn share_is_over(script: &Script) {
    script.push(SESSION, Ok::<_, RevalidatorError>(true));
    script.push(OPEN, Err::<SharedScope, _>(UserShareError::NotFound));
}

fn folder_stands(script: &Script, folder_id: Uuid) {
    share_stands(script);
    script.push(
        WATCH,
        Ok::<_, FolderWatchError>(FolderWatch {
            folder_id,
            seq: 4,
            items: HashMap::from([(FILE, Some(PHOTO))]),
        }),
    );
}

fn changed(script: &Script, changes: FolderChanges) {
    share_stands(script);
    script.push(CHANGES, Ok::<_, FolderWatchError>(changes));
}

fn photo() -> NodeView {
    let when = Timestamp::from_unix_micros(0);
    NodeView {
        id: FILE,
        parent_id: Some(FOLDER),
        kind: NodeKind::File,
        name: "a".to_owned(),
        state: NodeState::Live,
        current_revision_id: Some(REVISION),
        size: Some(9),
        content_hash: Some(PHOTO),
        media_type: None,
        client_mtime: None,
        created_at: when,
        updated_at: when,
        seq: 5,
        thumb_state: ThumbState::Pending,
        vault: false,
    }
}

/// No look without a wake, so a test decides when one happens.
fn on_wake_only() -> RealtimeLimits {
    RealtimeLimits {
        shared_recheck: Duration::from_secs(600),
        ..RealtimeLimits::default()
    }
}

/// A socket that has the folder open.
async fn following(realtime: &Realtime) -> Client {
    folder_stands(&realtime.script, FOLDER);
    let mut client = realtime.connect().await;
    client.frame().await;
    client.send(&open_shared(FOLDER)).await;
    assert_eq!(client.frame().await, opened(FOLDER));
    client
}

/// The socket has nothing more to say: its next frame is the answer to a ping.
async fn silent(client: &mut Client) {
    client.send(&ping(1)).await;
    assert_eq!(client.frame().await, [0x24, 1, 0, 0, 0]);
}

#[tokio::test]
async fn a_change_in_the_open_folder_is_pushed_at_the_wake_of_the_owners_feed() {
    // Arrange
    let realtime = Realtime::start(on_wake_only()).await;
    let mut client = following(&realtime).await;
    let other = Uuid::from_u128(0xF3);
    changed(
        &realtime.script,
        FolderChanges {
            gone: vec![(other, 6)],
            here: vec![photo()],
            more: false,
        },
    );

    // Act
    realtime.feed.wake(MEMBER_ACCOUNT);
    silent(&mut client).await;
    realtime.feed.wake(OWNER);
    let frames = [client.frame().await, client.frame().await];

    // Assert: a file with its revision, size and hash, and no media type.
    let item = [
        FOLDER.as_bytes().as_slice(),
        &5u64.to_le_bytes(),
        FILE.as_bytes(),
        &[0, 1, 0x02, 0x10, b'a', 0b0111],
        REVISION.as_bytes(),
        &9u64.to_le_bytes(),
        &[7; 32],
    ];
    assert_eq!(frames, [gone(FOLDER, other, 6), frame(0x31, &item)]);
    silent(&mut client).await;
    realtime.stop().await;
}

#[tokio::test]
async fn changes_that_come_in_parts_are_read_to_the_end_at_one_wake() {
    // Arrange
    let realtime = Realtime::start(on_wake_only()).await;
    let mut client = following(&realtime).await;
    for (seq, more) in [(6, true), (7, true), (8, false)] {
        changed(
            &realtime.script,
            FolderChanges {
                gone: vec![(FILE, seq)],
                more,
                ..FolderChanges::default()
            },
        );
    }

    // Act
    realtime.feed.wake(OWNER);
    let frames = [
        client.frame().await,
        client.frame().await,
        client.frame().await,
    ];

    // Assert: the session and the share are read again before each part.
    assert_eq!(frames, [6, 7, 8].map(|seq| gone(FOLDER, FILE, seq)));
    silent(&mut client).await;
    assert_eq!(realtime.script.calls(OPEN), 4);
    realtime.stop().await;
}

#[tokio::test]
async fn the_end_of_a_share_is_noticed_without_a_wake_and_nothing_is_pushed_after_it() {
    // Arrange
    let limits = RealtimeLimits {
        shared_recheck: Duration::from_millis(50),
        ..RealtimeLimits::default()
    };
    let realtime = Realtime::start(limits).await;
    folder_stands(&realtime.script, FOLDER);
    changed(&realtime.script, FolderChanges::default());
    share_is_over(&realtime.script);
    let mut client = realtime.connect().await;
    client.frame().await;

    // Act
    client.send(&open_shared(FOLDER)).await;
    let frames = [client.frame().await, client.frame().await];
    realtime.feed.wake(OWNER);

    // Assert
    assert_eq!(frames, [opened(FOLDER), ended(1)]);
    silent(&mut client).await;
    assert_eq!(realtime.script.calls(CHANGES), 1);
    realtime.stop().await;
}

#[tokio::test]
async fn a_folder_that_cannot_be_followed_is_refused_with_its_reason() {
    // Arrange
    let realtime = Realtime::start(on_wake_only()).await;
    share_is_over(&realtime.script);
    for error in [FolderWatchError::NotFound, FolderWatchError::TooLarge] {
        share_stands(&realtime.script);
        realtime.script.push(WATCH, Err::<FolderWatch, _>(error));
    }
    let mut client = realtime.connect().await;
    client.frame().await;

    // Act
    let mut answers = Vec::new();
    for _ in 0..3 {
        client.send(&open_shared(FOLDER)).await;
        answers.push(client.frame().await);
    }

    // Assert
    assert_eq!(answers, [ended(1), ended(2), ended(3)]);
    silent(&mut client).await;
    realtime.stop().await;
}

#[tokio::test]
async fn a_session_that_ended_closes_the_socket_before_the_folder_is_read() {
    // Arrange
    let realtime = Realtime::start(on_wake_only()).await;
    let mut client = following(&realtime).await;
    realtime
        .script
        .push(SESSION, Ok::<_, RevalidatorError>(false));

    // Act
    realtime.feed.wake(OWNER);
    let code = client.close_code().await;

    // Assert
    assert_eq!(code, Some(4401));
    assert_eq!(realtime.script.calls(CHANGES), 0);
    realtime.stop().await;
}

#[tokio::test]
async fn one_folder_is_followed_at_a_time_until_it_is_closed() {
    // Arrange
    let realtime = Realtime::start(on_wake_only()).await;
    let mut client = following(&realtime).await;
    let second = Uuid::from_u128(0xE0);
    folder_stands(&realtime.script, second);
    changed(
        &realtime.script,
        FolderChanges {
            gone: vec![(FILE, 8)],
            ..FolderChanges::default()
        },
    );

    // Act
    client.send(&open_shared(second)).await;
    let reopened = client.frame().await;
    client.send(&frame(0x11, &[FOLDER.as_bytes()])).await;
    silent(&mut client).await;
    realtime.feed.wake(OWNER);
    let pushed = client.frame().await;
    client.send(&frame(0x11, &[second.as_bytes()])).await;
    silent(&mut client).await;
    let waiting = realtime.feed.wakes(OWNER);

    // Assert
    assert_eq!(reopened, opened(second));
    assert_eq!(
        pushed,
        gone(second, FILE, 8),
        "closing the first folder leaves the second"
    );
    assert_eq!(waiting, 0, "a closed folder waits for no feed");
    realtime.stop().await;
}

#[tokio::test]
async fn previews_of_files_in_the_open_folder_are_pushed_and_no_others_of_the_owner() {
    // Arrange
    let thumbs = Arc::new(TestThumbs::default());
    let notifier: Arc<dyn ThumbNotifier> = thumbs.clone();
    let realtime = Realtime::start_with(on_wake_only(), Some(notifier)).await;
    let mut client = following(&realtime).await;
    let ready = |account, content_hash| {
        ThumbWake::Event(ThumbEvent {
            account,
            content_hash,
            state: ThumbState::Ready,
        })
    };
    let stranger = Uuid::from_u128(0xE1);

    // Act
    thumbs.wake(ready(OWNER, FileHash::from_bytes([9; 32])));
    thumbs.wake(ready(stranger, PHOTO));
    thumbs.wake(ready(OWNER, PHOTO));
    let pushed = client.frame().await;

    // Assert
    assert_eq!(pushed, frame(0x34, &[FOLDER.as_bytes(), &[7; 32], &[2]]));
    silent(&mut client).await;
    realtime.stop().await;
}

#[tokio::test]
async fn a_socket_that_lost_previews_is_told_to_read_the_folder_again() {
    // Arrange
    let thumbs = Arc::new(TestThumbs::default());
    let notifier: Arc<dyn ThumbNotifier> = thumbs.clone();
    let realtime = Realtime::start_with(on_wake_only(), Some(notifier)).await;
    let mut client = following(&realtime).await;
    folder_stands(&realtime.script, FOLDER);

    // Act
    thumbs.wake(ThumbWake::Lagged);
    let frames = [client.frame().await, client.frame().await];

    // Assert
    assert_eq!(frames[0][..2], [0x23, 4]);
    assert_eq!(frames[1], opened(FOLDER));
    realtime.stop().await;
}
