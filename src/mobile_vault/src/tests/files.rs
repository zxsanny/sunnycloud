//! Files and folders in an open vault.

use std::sync::Arc;

use serde_json::json;

use super::Device;
use super::server::{HostFile, Phone, Progress, Revision};
use crate::{PhoneVaultError, VaultEntry};

const CHUNK: usize = 1 << 20;

fn content(len: usize) -> Vec<u8> {
    let marker = b"the readable words of this file ";
    marker.iter().copied().cycle().take(len).collect()
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|part| part == needle)
}

#[tokio::test]
async fn files_come_back_as_they_were_and_the_server_never_sees_them() {
    // Arrange
    let (device, _, root) = Device::with_vault().await;
    let lengths = [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 3 * CHUNK];
    for len in lengths {
        let name = format!("scan {len}.pdf");
        device.add(root, &name, &content(len)).await.unwrap();
    }

    // Act
    let mut saved = Vec::new();
    for len in lengths {
        let entry = device.entry(root, &format!("scan {len}.pdf")).await;
        let (result, target) = device.save(entry).await;
        result.unwrap();
        let whole = *target.bytes.lock().unwrap() == content(len);
        saved.push((whole, target.ended.lock().unwrap().clone()));
    }

    // Assert
    assert_eq!(saved, vec![(true, vec![true]); lengths.len()]);
    assert_eq!(device.working_files(), 0);
    let state = device.server.lock().unwrap();
    for Revision {
        content: stored,
        client_meta,
    } in state.revisions.values()
    {
        assert!(!holds(stored, b"readable words"));
        let keys: Vec<_> = client_meta.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["vault_envelope"]);
    }
    // With the space, which base64url does not have: six sealed names hold "scan" by chance once in 1,900 runs.
    let names = state.items.values().map(|(_, item)| &item.name);
    assert_eq!(names.filter(|name| name.contains("scan ")).count(), 0);
}

#[tokio::test]
async fn names_are_checked_before_anything_is_sent_and_listed_as_a_person_expects() {
    // Arrange
    let (device, _, root) = Device::with_vault().await;
    device.add(root, "Will.odt", b"a").await.unwrap();
    device.add(root, "archive.zip", b"b").await.unwrap();
    device.add(root, "damaged.txt", b"c").await.unwrap();
    let taxes = device.vault.create_folder(root, "Taxes".to_owned()).await;
    let node = |entry: VaultEntry| entry.node_id;
    let (will, damaged) = (
        node(device.entry(root, "Will.odt").await),
        node(device.entry(root, "damaged.txt").await),
    );
    {
        let mut state = device.server.lock().unwrap();
        let copy = " (conflict copy 2026-11-05 14-30 laptop)";
        let name = &mut state.items.get_mut(&will).unwrap().1.name;
        name.push_str(copy);
        let name = &mut state.items.get_mut(&damaged).unwrap().1.name;
        let flipped = if name.starts_with('A') { "B" } else { "A" };
        name.replace_range(0..1, flipped);
    }
    let before = device.server.lock().unwrap().items.len();

    // Act
    let mut refused = Vec::new();
    for name in [&*"ї".repeat(257), "a/b", "", "ARCHIVE.ZIP"] {
        refused.push(device.add(root, name, b"d").await.unwrap_err());
        let folder = device.vault.create_folder(root, name.to_owned()).await;
        refused.push(folder.unwrap_err());
    }
    let after = device.server.lock().unwrap().items.len();
    device.add(root, &"ї".repeat(256), b"e").await.unwrap();
    let listed = device.names(root).await;

    // Assert
    let expected = [
        PhoneVaultError::NameTooLong { limit: 256 },
        PhoneVaultError::NameNotAllowed,
        PhoneVaultError::NameNotAllowed,
        PhoneVaultError::NameTaken,
    ];
    let twice: Vec<_> = expected.into_iter().flat_map(|e| [e.clone(), e]).collect();
    assert_eq!(refused, twice);
    assert_eq!(before, after);
    let names = [
        "archive.zip",
        "Taxes",
        "Will (conflict copy 2026-11-05 14-30 laptop).odt",
    ];
    let mut expected: Vec<_> = names.iter().map(|name| Some((*name).to_owned())).collect();
    expected.extend([Some("ї".repeat(256)), None]);
    assert_eq!(listed, expected);
    assert!(taxes.is_ok());
}

#[tokio::test]
async fn a_renamed_file_still_opens_and_a_damaged_entry_can_be_deleted() {
    // Arrange
    let (device, _, root) = Device::with_vault().await;
    device.add(root, "Will.odt", b"the will").await.unwrap();
    let entry = device.entry(root, "Will.odt").await;

    // Act
    let other_case = device.vault.rename(entry, "will.ODT".to_owned()).await;
    let (saved, target) = device.save(device.entry(root, "will.ODT").await).await;
    let mut unreadable = device.entry(root, "will.ODT").await;
    unreadable.listed = "x".to_owned();
    let (not_saved, untouched) = device.save(unreadable.clone()).await;
    let deleted = device.vault.delete(unreadable).await;

    // Assert
    assert_eq!((other_case, saved, deleted), (Ok(()), Ok(()), Ok(())));
    assert_eq!(*target.bytes.lock().unwrap(), b"the will");
    assert_eq!(not_saved, Err(PhoneVaultError::FileDamaged));
    assert_eq!(*untouched.ended.lock().unwrap(), [false]);
    assert!(device.names(root).await.is_empty());
}

/// What a server could do to a file. Nothing of it may reach the host, not even the good part before the damage.
#[tokio::test]
async fn a_file_changed_on_the_server_is_never_saved() {
    // Arrange
    let (device, _, root) = Device::with_vault().await;
    device
        .add(root, "a.bin", &content(3 * CHUNK))
        .await
        .unwrap();
    device
        .add(root, "b.bin", &content(3 * CHUNK))
        .await
        .unwrap();
    let (a, b) = (
        device.entry(root, "a.bin").await,
        device.entry(root, "b.bin").await,
    );
    let revisions = device.server.lock().unwrap().revisions.clone();
    let (first, second) = (
        &revisions[&a.revision.unwrap()],
        &revisions[&b.revision.unwrap()],
    );
    let sealed = CHUNK + 16;
    let with = |content: Vec<u8>| Revision {
        content,
        client_meta: first.client_meta.clone(),
    };
    let bytes = &first.content;
    let mut flipped = bytes.clone();
    flipped[2 * sealed + 5] ^= 1;
    let reordered = [
        &bytes[sealed..2 * sealed],
        &bytes[..sealed],
        &bytes[2 * sealed..],
    ];
    let foreign = [&bytes[..2 * sealed], &second.content[2 * sealed..]];
    let cases = [
        with(flipped),
        with(bytes[..2 * sealed].to_vec()),
        with(reordered.concat()),
        with(foreign.concat()),
        with([&bytes[..], b"more"].concat()),
        with(Vec::new()),
        second.clone(),
        Revision {
            client_meta: json!({}),
            ..first.clone()
        },
    ];

    // Act
    let (genuine, _) = device.save(a.clone()).await;
    let mut seen = Vec::new();
    for case in cases {
        let revision = a.revision.unwrap();
        device
            .server
            .lock()
            .unwrap()
            .revisions
            .insert(revision, case);
        let (saved, target) = device.save(a.clone()).await;
        let written = target.bytes.lock().unwrap().len();
        seen.push((saved, written, target.ended.lock().unwrap().clone()));
    }

    // Assert
    assert_eq!(genuine, Ok(()));
    for case in seen {
        assert_eq!(case, (Err(PhoneVaultError::FileDamaged), 0, vec![false]));
    }
    assert_eq!(device.working_files(), 0);
}

#[tokio::test]
async fn a_file_above_the_servers_limit_is_refused_before_anything_is_sent() {
    // Arrange
    let (phone, server) = Phone::new();
    let mut device = Device::new();
    server.lock().unwrap().limit = CHUNK as u64;
    (device.phone, device.server) = (phone, server);
    device.restarted();
    device.create().await.unwrap();
    let root = device.listed(0).root;

    // Act
    let at_the_limit = device.add(root, "a.bin", &content(CHUNK)).await;
    let above = device.add(root, "b.bin", &content(CHUNK + 1)).await;

    // Assert
    assert_eq!(at_the_limit, Ok(()));
    let limit = CHUNK as u64;
    assert_eq!(above, Err(PhoneVaultError::FileTooLarge { limit }));
    assert_eq!(device.server.lock().unwrap().revisions.len(), 1);
    assert_eq!(device.working_files(), 0);
}

/// `lock` on a thread of its own, as soon as the first chunk is done.
#[tokio::test(flavor = "multi_thread")]
async fn the_lock_stops_a_file_that_is_being_encrypted() {
    // Arrange
    let (device, _, root) = Device::with_vault().await;
    let progress = Arc::new(Progress::default());
    let seen = Arc::clone(&progress);
    let vault = Arc::clone(&device.vault);
    let locking = std::thread::spawn(move || {
        while seen.0.lock().unwrap().is_empty() {
            std::thread::yield_now();
        }
        vault.lock();
    });

    // Act
    let file = Arc::new(HostFile(content(64 * CHUNK)));
    let added = device.vault.add(root, "a.bin".to_owned(), file, progress);
    let added = added.await;

    // Assert
    locking.join().unwrap();
    assert_eq!(added, Err(PhoneVaultError::Locked));
    assert!(device.server.lock().unwrap().revisions.is_empty());
    assert_eq!(device.working_files(), 0);
}
