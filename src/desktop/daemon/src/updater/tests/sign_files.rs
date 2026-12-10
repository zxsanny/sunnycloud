//! The library half of `update-sign`: key-file rules and verify-before-write. Signing runs on Unix only:
//! elsewhere the tool refuses every key file.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::{EXPIRES_IN_30_DAYS, TestKey, manifest, payload, seed};
use crate::updater::sign::{SignArgs, SignError, sign, signature_path};
use crate::updater::{Slot, verify_signature};

/// A manifest and a key file holding `key`'s seed with `mode`.
fn workspace(key: TestKey, mode: u32) -> (TempDir, PathBuf, PathBuf) {
    let dir = TempDir::new().expect("temp dir");
    let manifest_path = dir.path().join("update-manifest.json");
    fs::write(
        &manifest_path,
        manifest("1.0.1", 7, EXPIRES_IN_30_DAYS, &payload()),
    )
    .expect("manifest");
    let key_path = dir.path().join("active.key");
    write_key(&key_path, &seed(key), mode);
    (dir, manifest_path, key_path)
}

fn write_key(path: &Path, bytes: &[u8], mode: u32) {
    fs::write(path, bytes).expect("key file");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("chmod");
}

#[test]
fn sign_writes_a_signature_the_daemon_accepts() {
    for (key, slot) in [(TestKey::A, Slot::Active), (TestKey::R, Slot::Recovery)] {
        // Arrange
        let (_dir, manifest_path, key_path) = workspace(key, 0o600);

        // Act
        let written = sign(&SignArgs {
            manifest: manifest_path.clone(),
            key: key_path,
            slot,
        })
        .expect("signed");

        // Assert
        assert_eq!(written, signature_path(&manifest_path));
        let manifest_bytes = fs::read(&manifest_path).expect("manifest");
        let signature = fs::read(&written).expect("sig");
        assert_eq!(verify_signature(&manifest_bytes, &signature), Ok(slot));
    }
}

#[test]
fn sign_refuses_a_key_that_does_not_match_the_slot() {
    // Arrange
    let (_dir, manifest_path, key_path) = workspace(TestKey::B, 0o600);

    // Act
    let outcome = sign(&SignArgs {
        manifest: manifest_path.clone(),
        key: key_path,
        slot: Slot::Active,
    });

    // Assert
    assert!(
        matches!(outcome, Err(SignError::WrongKey("active"))),
        "{outcome:?}"
    );
    assert!(!signature_path(&manifest_path).exists());
}

#[test]
fn sign_refuses_a_key_file_others_can_read_or_a_symlink() {
    // Arrange
    let (dir, manifest_path, key_path) = workspace(TestKey::A, 0o640);
    let link = dir.path().join("link.key");
    std::os::unix::fs::symlink(&key_path, &link).expect("symlink");

    // Act
    let group_readable = sign(&SignArgs {
        manifest: manifest_path.clone(),
        key: key_path,
        slot: Slot::Active,
    });
    let symlink = sign(&SignArgs {
        manifest: manifest_path.clone(),
        key: link,
        slot: Slot::Active,
    });

    // Assert
    assert!(
        matches!(group_readable, Err(SignError::KeyFilePermissions)),
        "{group_readable:?}"
    );
    assert!(
        matches!(symlink, Err(SignError::KeyFilePermissions)),
        "{symlink:?}"
    );
    assert!(!signature_path(&manifest_path).exists());
}

#[test]
fn sign_refuses_a_short_key_file_and_a_malformed_manifest() {
    // Arrange
    let (dir, manifest_path, key_path) = workspace(TestKey::A, 0o600);
    let short_key = dir.path().join("short.key");
    write_key(&short_key, &seed(TestKey::A)[..31], 0o600);
    let bad_manifest = dir.path().join("bad.json");
    fs::write(&bad_manifest, br#"{"format": 2}"#).expect("bad manifest");

    // Act
    let short = sign(&SignArgs {
        manifest: manifest_path,
        key: short_key,
        slot: Slot::Active,
    });
    let malformed = sign(&SignArgs {
        manifest: bad_manifest,
        key: key_path,
        slot: Slot::Active,
    });

    // Assert
    assert!(matches!(short, Err(SignError::KeyFileLength)), "{short:?}");
    assert!(
        matches!(malformed, Err(SignError::Manifest)),
        "{malformed:?}"
    );
}
