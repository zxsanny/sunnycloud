//! Making, opening and locking a vault.

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;

use sync_core_proto::NodeKind;

use super::{Device, PASSPHRASE};
use crate::{PhoneVaultError, VaultState};

#[tokio::test]
async fn a_vault_is_made_once_and_only_with_a_strong_passphrase() {
    // Arrange
    let device = Device::new();
    let weak = ["tidalmosaic", "password2026"].map(str::to_owned);

    // Act
    let none = device.vault.state().await;
    let mut refused = Vec::new();
    for passphrase in weak {
        refused.push(device.vault.create(passphrase, "Vault".to_owned()).await);
    }
    let left = device.server.lock().unwrap().items.len();
    let recovery_key = device.create().await.unwrap();
    let second = device.create().await;

    // Assert
    let max_file_bytes = 100 << 20;
    assert_eq!(none, Ok(VaultState::None { max_file_bytes }));
    assert_eq!(
        refused,
        [
            Err(PhoneVaultError::PassphraseTooShort),
            Err(PhoneVaultError::PassphraseTooWeak),
        ]
    );
    assert_eq!(left, 0, "a refused passphrase leaves nothing on the server");
    assert_eq!(second, Err(PhoneVaultError::VaultExists));
    let state = device.server.lock().unwrap();
    let (vault, header) = state.vault.as_ref().unwrap();
    assert_eq!(state.items[&vault.root].1.kind, NodeKind::Folder);
    let stored = String::from_utf8_lossy(header);
    assert!(!stored.contains(PASSPHRASE) && !stored.contains(&recovery_key));
}

#[tokio::test]
async fn a_lost_answer_neither_loses_the_recovery_key_nor_leaves_a_folder() {
    // Arrange
    let (made, unmade) = (Device::new(), Device::new());
    made.server.lock().unwrap().lose_answer = Some(true);
    unmade.server.lock().unwrap().lose_answer = Some(false);

    // Act
    let recovery_key = made.create().await.unwrap();
    let failed = unmade.create().await;

    // Assert
    made.vault.lock();
    made.vault.unlock_with_recovery(recovery_key).await.unwrap();
    assert_eq!(failed, Err(PhoneVaultError::ServerUnreachable));
    assert!(unmade.server.lock().unwrap().items.is_empty());
}

#[tokio::test]
async fn neither_a_lock_nor_a_phone_without_space_loses_the_recovery_key_of_a_new_vault() {
    // Arrange: where the phone keeps its records there is a file, so nothing can be written.
    let (locked, full) = (Device::new(), Device::new());
    std::fs::write(full.directory.path().join("known"), "").unwrap();

    // Act
    let (first, ()) = tokio::join!(locked.create(), async {
        tokio::task::yield_now().await;
        locked.vault.lock();
    });
    let second = full.create().await;

    // Assert
    assert_eq!(locked.vault.state().await, Ok(VaultState::Locked));
    assert!(matches!(
        full.vault.state().await,
        Ok(VaultState::Open { .. })
    ));
    let opened = locked.vault.unlock_with_recovery(first.unwrap()).await;
    assert!(opened.is_ok());
    assert!(second.is_ok());
}

#[tokio::test]
async fn a_known_vault_opens_on_a_phone_without_space() {
    // Arrange
    let (device, _, root) = Device::with_vault().await;
    device.vault.lock();
    let records = device.directory.path().join("known");
    let allow = |mode| std::fs::set_permissions(&records, Permissions::from_mode(mode)).unwrap();
    allow(0o500);

    // Act
    let opened = device.unlock().await;
    allow(0o700);

    // Assert
    assert_eq!(opened, Ok(root));
}

#[tokio::test]
async fn the_passphrase_and_the_recovery_key_open_the_vault_and_a_wrong_one_is_reported_once() {
    // Arrange
    let (device, recovery_key, root) = Device::with_vault().await;
    device.vault.lock();
    let reports = || device.server.lock().unwrap().reports;

    // Act
    let locked = device.vault.state().await;
    let wrong = device.vault.unlock("not the passphrase".to_owned()).await;
    let reported = reports();
    let incomplete = device.vault.unlock_with_recovery("60RK 4CSM".to_owned());
    let incomplete = incomplete.await;
    let opened = device.unlock().await;
    device.vault.lock();
    let recovered = device.vault.unlock_with_recovery(recovery_key).await;

    // Assert
    assert_eq!(locked, Ok(VaultState::Locked));
    assert_eq!(wrong, Err(PhoneVaultError::WrongPassphrase));
    assert_eq!(incomplete, Err(PhoneVaultError::RecoveryKeyIncomplete));
    assert_eq!((opened, recovered), (Ok(root), Ok(root)));
    assert_eq!((reported, reports()), (1, 1));
}

#[tokio::test]
async fn another_vault_is_refused_until_the_person_says_that_it_is_expected() {
    // Arrange
    let (mut device, _, _) = Device::with_vault().await;
    let (other, _, _) = Device::with_vault().await;
    let replaced = other.server.lock().unwrap().vault.clone();
    device.server.lock().unwrap().vault = replaced;
    device.restarted();

    // Act
    let refused = device.unlock().await;
    let reports = device.server.lock().unwrap().reports;
    device.vault.forget_known_vault().await.unwrap();
    let accepted = device.unlock().await;

    // Assert
    assert_eq!(refused, Err(PhoneVaultError::NotTheKnownVault));
    assert_eq!(reports, 0, "the passphrase was not tried");
    assert!(accepted.is_ok());
}

#[tokio::test]
async fn a_damaged_header_opens_nothing() {
    // Arrange
    let (device, _, _) = Device::with_vault().await;
    device.vault.lock();
    device.vault.forget_known_vault().await.unwrap();
    {
        let mut state = device.server.lock().unwrap();
        let header = &mut state.vault.as_mut().unwrap().1;
        *header.last_mut().unwrap() ^= 1;
    }

    // Act
    let refused = device.unlock().await;

    // Assert
    assert!(refused.is_err());
    assert_eq!(device.vault.state().await, Ok(VaultState::Locked));
}

#[tokio::test]
async fn the_lock_and_a_sign_out_end_the_use_of_the_vault() {
    // Arrange
    let (device, _, root) = Device::with_vault().await;

    // Act
    let (opening, ()) = tokio::join!(device.unlock(), async {
        tokio::task::yield_now().await;
        device.vault.lock();
    });
    let after_lock = device.vault.list(root).await;
    device.unlock().await.unwrap();
    device.server.lock().unwrap().signed_in = false;
    let signed_out = device.vault.list(root).await;
    device.server.lock().unwrap().signed_in = true;
    let signed_in_again = device.vault.list(root).await;

    // Assert
    assert_eq!(opening, Err(PhoneVaultError::Locked));
    assert_eq!(after_lock, Err(PhoneVaultError::Locked));
    assert_eq!(signed_out, Err(PhoneVaultError::NotSignedIn));
    assert_eq!(signed_in_again, Err(PhoneVaultError::Locked));
}
