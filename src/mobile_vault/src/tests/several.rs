//! Several vaults of one person, and those that others share with them (ADR-024, ADR-021).

use sync_core_proto::NodeKind;
use uuid::Uuid;

use super::server::id;
use super::{Device, PASSPHRASE};
use crate::known::RecordPlace;
use crate::{ListedVault, PhoneVaultError, VaultEntry, VaultState};

const OTHER: &str = "walnut copper violin glacier orbit thimble";

/// A person with the vaults "Papers" and "Family", which has a passphrase of its own; none is open.
async fn with_two() -> Device {
    let device = Device::new();
    device.create_named("Papers", PASSPHRASE).await.unwrap();
    device.create_named("Family", OTHER).await.unwrap();
    device.vault.lock();
    device
}

/// Bob's vault, shared with the person, as the only one on `device`.
async fn with_shared(read_only: bool) -> (Device, ListedVault) {
    let (device, _, _) = Device::with_vault().await;
    device.vault.lock();
    let mut state = device.server.lock().unwrap();
    let (vault, _) = &mut state.vaults[0];
    vault.id = id(7);
    vault.shared_by = Some("Bob".to_owned());
    vault.read_only = read_only;
    let vault = vault.clone();
    state.through.clear();
    drop(state);
    (device, vault)
}

/// The names of the phone's records.
fn records(device: &Device) -> Vec<String> {
    let files = std::fs::read_dir(device.directory.path().join("known")).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    names.collect()
}

#[tokio::test]
async fn every_vault_is_listed_and_opens_with_its_own_passphrase_one_at_a_time() {
    // Arrange
    let device = with_two().await;

    // Act
    let listed = device.vault.state().await.unwrap();
    let wrong = device.unlock_at(1, PASSPHRASE).await;
    let first = device.unlock_at(0, PASSPHRASE).await;
    device
        .add(device.listed(0).root, "Will.odt", b"will")
        .await
        .unwrap();
    let second = device.unlock_at(1, OTHER).await;
    let now = device.vault.state().await.unwrap();

    // Assert
    let VaultState::Closed { vaults, .. } = listed else {
        panic!("no vault is open");
    };
    let names: Vec<_> = vaults.iter().map(|vault| vault.name.as_str()).collect();
    assert_eq!(names, ["Papers", "Family"]);
    assert_eq!(wrong, Err(PhoneVaultError::WrongPassphrase));
    assert_eq!(device.server.lock().unwrap().reports, [vaults[1].id]);
    assert_eq!((first, second), (Ok(()), Ok(())));
    let vault = vaults[1].clone();
    assert_eq!(now, VaultState::Open { vault });
    let other = device.names(device.listed(0).root).await;
    assert_eq!(other, [None], "the first vault's keys are gone");
}

#[tokio::test]
async fn the_next_vault_opens_without_a_question_after_the_oldest_was_erased() {
    // Arrange
    let mut device = with_two().await;
    device.server.lock().unwrap().vaults.remove(0);
    device.restarted();

    // Act
    let opened = device.unlock_at(0, OTHER).await;

    // Assert
    assert_eq!(opened, Ok(()));
}

#[tokio::test]
async fn a_vault_put_in_the_place_of_another_known_one_is_refused() {
    // Arrange
    let device = with_two().await;
    {
        let mut state = device.server.lock().unwrap();
        state.vaults[0].1.bytes = state.vaults[1].1.bytes.clone();
    }

    // Act
    let refused = device.unlock_at(0, OTHER).await;

    // Assert
    assert_eq!(refused, Err(PhoneVaultError::NotTheKnownVault));
    assert!(device.server.lock().unwrap().reports.is_empty());
}

#[tokio::test]
async fn an_own_vault_is_compared_with_its_record_whatever_id_the_answer_names() {
    // Arrange
    let (device, other) = (with_two().await, with_two().await);
    let mut made_up = other.server.lock().unwrap().vaults[1].1.clone();
    made_up.vault = id(99);
    device.server.lock().unwrap().vaults[0].1 = made_up;

    // Act
    let refused = device.unlock_at(0, OTHER).await;

    // Assert
    assert_eq!(refused, Err(PhoneVaultError::NotTheKnownVault));
}

#[tokio::test]
async fn a_new_vault_never_takes_the_record_of_a_known_one() {
    // Arrange: the server gives a new vault the id of the first one.
    let device = with_two().await;
    let known = device.directory.path().join("known");
    let read = || {
        let mut all = records(&device);
        all.sort();
        let bytes = all.iter().map(|name| std::fs::read(known.join(name)));
        bytes.map(Result::unwrap).collect::<Vec<_>>()
    };
    let before = read();
    device.server.lock().unwrap().next_vault = Some(device.listed(0).id);

    // Act
    let made = device.create_named("Third", PASSPHRASE).await;

    // Assert
    assert!(made.is_ok());
    assert_eq!(read(), before);
}

#[tokio::test]
async fn an_older_header_is_refused_also_under_a_new_id_until_the_person_accepts_that_very_header()
{
    // Arrange: the passphrase was changed on the web, and this phone has opened the vault since.
    let (device, _, _) = Device::with_vault().await;
    device.vault.lock();
    let old = device.server.lock().unwrap().vaults[0].1.bytes.clone();
    let platform = vault_core::Platform::WebOrMobile;
    let keys = vault_core::unlock(&old, PASSPHRASE, None, platform).unwrap();
    let (costs, random) = (vault_core::KdfParams::default(), &mut vault_core::OsRandom);
    let new = vault_core::rewrap_header(&keys, &old, OTHER, costs, None, random).unwrap();
    device.server.lock().unwrap().vaults[0].1.bytes = new.header_bytes.to_vec();
    device.unlock_at(0, OTHER).await.unwrap();
    device.vault.lock();
    {
        let mut state = device.server.lock().unwrap();
        let (vault, header) = &mut state.vaults[0];
        (vault.id, header.vault, header.bytes) = (id(8), id(8), old);
    }

    // Act
    let refused = device.unlock().await;
    device.vault.forget_known_vault();
    let mistyped = device.unlock_at(0, OTHER).await;
    let accepted = device.unlock().await;
    device.vault.lock();
    let again = device.unlock().await;

    // Assert
    assert_eq!(refused, Err(PhoneVaultError::NotTheKnownVault));
    assert_eq!(mistyped, Err(PhoneVaultError::WrongPassphrase));
    assert_eq!((accepted, again), (Ok(()), Ok(())));
    assert_eq!(records(&device).len(), 1, "one record for one vault");
}

#[tokio::test]
async fn the_record_of_the_time_with_one_vault_is_found_and_moves_to_its_vault() {
    // Arrange: the file has the name that the app gave it before.
    let mut device = with_two().await;
    let known = device.directory.path().join("known");
    let account = device.server.lock().unwrap().account.clone();
    let key = format!("{}\n{}", account.server_url, account.root);
    let old = known.join(sc_ids::hash_block(key.as_bytes()).to_string());
    let record = |device: &Device, at: usize| {
        let vault = device.server.lock().unwrap().vaults[at].1.clone();
        let place = RecordPlace::new(device.directory.path(), &account, vault.vault, false);
        place.read(&vault.bytes).unwrap().record.unwrap()
    };
    let second = record(&device, 1);
    std::fs::remove_dir_all(&known).unwrap();
    std::fs::create_dir(&known).unwrap();
    std::fs::write(&old, &second).unwrap();
    device.restarted();

    // Act
    let first = device.unlock_at(0, PASSPHRASE).await;
    let kept = old.exists();
    let opened = device.unlock_at(1, OTHER).await;

    // Assert
    assert_eq!((first, opened), (Ok(()), Ok(())));
    assert!(kept, "opening another vault leaves the record alone");
    assert!(!old.exists());
    assert_eq!(record(&device, 1), second);
}

#[tokio::test]
async fn a_shared_vault_is_used_through_its_share() {
    // Arrange
    let (device, vault) = with_shared(false).await;

    // Act
    let wrong = device.unlock_at(0, OTHER).await;
    device.unlock().await.unwrap();
    device.add(vault.root, "Will.odt", b"will").await.unwrap();
    let entry = device.entry(vault.root, "Will.odt").await;
    let (saved, target) = device.save(entry.clone()).await;
    let renamed = device.vault.rename(entry.clone(), "Old.odt".to_owned());
    renamed.await.unwrap();
    device.vault.delete(entry).await.unwrap();

    // Assert
    assert_eq!(wrong, Err(PhoneVaultError::WrongPassphrase));
    assert_eq!(saved, Ok(()));
    assert_eq!(*target.bytes.lock().unwrap(), b"will");
    let state = device.server.lock().unwrap();
    assert_eq!(state.reports, [vault.id]);
    assert!(state.through.iter().all(|share| *share == Some(vault.id)));
}

#[tokio::test]
async fn a_shared_vault_and_an_own_one_never_refuse_each_other() {
    // Arrange: the server gives the shared vault the id of the own one.
    let (device, _, _) = Device::with_vault().await;
    let (bob, mut vault) = with_shared(false).await;
    let mut offered = bob.server.lock().unwrap().vaults[0].1.clone();
    offered.vault = device.listed(0).id;
    vault.id = id(9);
    let push = |shared| device.server.lock().unwrap().vaults.push(shared);
    push((vault, offered));

    // Act
    let shared = device.unlock_at(1, PASSPHRASE).await;
    let own = device.unlock_at(0, PASSPHRASE).await;

    // Assert
    assert_eq!((shared, own), (Ok(()), Ok(())));
}

#[tokio::test]
async fn a_vault_that_may_only_be_viewed_is_read_and_never_changed() {
    // Arrange
    let (device, vault) = with_shared(true).await;
    device.unlock().await.unwrap();
    let root = vault.root;

    // Act
    let listed = device.vault.list(root).await;
    let read = device.server.lock().unwrap().through.len();
    let added = device.add(root, "Will.odt", b"will").await;
    let folder = device.vault.create_folder(root, "Taxes".to_owned()).await;
    let entry = VaultEntry {
        node_id: id(9),
        parent: root,
        kind: NodeKind::File,
        name: None,
        plain_name: None,
        listed: String::new(),
        revision: Some(id(10)),
        size: None,
        updated_at: None,
    };
    let renamed = device.vault.rename(entry.clone(), "A".to_owned()).await;
    let deleted = device.vault.delete(entry).await;

    // Assert
    assert_eq!(listed, Ok(Vec::new()));
    assert_eq!(renamed, Err(PhoneVaultError::ReadOnly));
    assert_eq!(deleted, Err(PhoneVaultError::ReadOnly));
    assert_eq!(added, Err(PhoneVaultError::ReadOnly));
    assert_eq!(folder, Err(PhoneVaultError::ReadOnly));
    let state = device.server.lock().unwrap();
    assert_eq!(state.through.len(), read, "nothing was sent");
}

#[tokio::test]
async fn a_vault_that_is_gone_is_named_as_that() {
    // Arrange
    let device = with_two().await;
    let mut vault = device.listed(0);
    vault.id = Uuid::nil();

    // Act
    let refused = device.vault.unlock(vault, PASSPHRASE.to_owned()).await;

    // Assert
    assert_eq!(refused, Err(PhoneVaultError::NoVault));
}
