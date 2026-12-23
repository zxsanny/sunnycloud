//! AZ-4015: the crate gives every byte of `vectors/vault-v1.json`, which `oracle/vault_oracle.py` made from the written
//! format without any code of this crate, and opens what the file holds. Every other test here would also pass with a
//! wrong label, a wrong Argon2 variant or another order of the random bytes. CI runs this natively and in V8.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::file::begin_encrypt_with;
use crate::kdf::argon2id;
use crate::prepare::prepared;
use crate::{
    EntryKind, FileEnvelope, FileId, KdfParams, NewVault, Platform, RandomSource, UnlockedVault,
    VaultError, begin_decrypt, create_vault, open_name, rewrap_header, seal_name, unlock,
    unlock_with_recovery,
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const FILE: &str = include_str!("../../vectors/vault-v1.json");

fn vectors() -> Value {
    serde_json::from_str(FILE).expect("the vector file is JSON")
}

fn text<'a>(vector: &'a Value, field: &str) -> &'a str {
    vector[field].as_str().expect("a text field")
}

fn number(vector: &Value, field: &str) -> u32 {
    let number = vector[field].as_u64().expect("a number field");
    u32::try_from(number).expect("a small number")
}

fn bytes(vector: &Value, field: &str) -> Vec<u8> {
    text(vector, field)
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            let pair = core::str::from_utf8(pair).expect("ASCII");
            u8::from_str_radix(pair, 16).expect("a hex field")
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn list<'a>(vectors: &'a Value, field: &str) -> &'a [Value] {
    vectors[field].as_array().expect("a list")
}

fn costs(vector: &Value) -> KdfParams {
    KdfParams {
        m_cost_kib: number(vector, "m_cost_kib"),
        t_cost: number(vector, "t_cost"),
        p_cost: 1,
    }
}

/// The random bytes that a vector lists; one more than those is `Rng`.
struct Listed(Vec<u8>);

impl Listed {
    fn of(vector: &Value) -> Self {
        Self(bytes(vector, "random"))
    }
}

impl RandomSource for Listed {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        if dest.len() > self.0.len() {
            return Err(VaultError::Rng);
        }
        let rest = self.0.split_off(dest.len());
        dest.copy_from_slice(&self.0);
        self.0 = rest;
        Ok(())
    }
}

fn create(vectors: &Value) -> NewVault {
    let vector = &vectors["vault"];
    let (passphrase, name) = (text(vector, "passphrase"), text(vector, "vault_name"));
    create_vault(passphrase, name, costs(vector), &mut Listed::of(vector))
        .expect("the new vault of the vector file")
}

fn opened(vectors: &Value) -> UnlockedVault {
    let vector = &vectors["vault"];
    let (header, recovery_key) = (bytes(vector, "header"), text(vector, "recovery_key"));
    unlock_with_recovery(&header, recovery_key, None, Platform::WebOrMobile)
        .expect("the header of the vector file")
}

#[test]
fn passphrase_keys_are_those_of_the_vector_file() {
    // Arrange
    let vectors = vectors();

    for vector in list(&vectors, "passphrase_keys") {
        let salt = bytes(vector, "salt").try_into().expect("16 bytes");
        let passphrase = prepared(text(vector, "passphrase"));

        // Act
        let key = argon2id(passphrase.as_bytes(), &costs(vector), &salt);

        // Assert
        let key = key.expect("enough memory");
        assert_eq!(hex(key.bytes()), text(vector, "key"), "{}", vector["name"]);
    }
}

#[test]
fn headers_are_those_of_the_vector_file_and_open() {
    // Arrange
    let vectors = vectors();
    let (vector, changed) = (&vectors["vault"], &vectors["changed_vault"]);

    // Act
    let created = create(&vectors);
    let rewrapped = rewrap_header(
        &created.vault,
        &created.header_bytes,
        text(changed, "passphrase"),
        costs(changed),
        None,
        &mut Listed::of(changed),
    )
    .expect("the passphrase change of the vector file");
    let opened = [vector, changed].map(|vector| {
        let (header, passphrase) = (bytes(vector, "header"), text(vector, "passphrase"));
        unlock(&header, passphrase, None, Platform::WebOrMobile)
    });

    // Assert
    let made = [
        (vector, &created.header_bytes),
        (changed, &rewrapped.header_bytes),
    ];
    for (vector, header) in made {
        assert_eq!(hex(header), text(vector, "header"), "{}", vector["name"]);
    }
    assert_eq!(created.recovery_key.as_str(), text(vector, "recovery_key"));
    for opened in opened {
        assert_eq!(
            opened.expect("the header opens").name(),
            text(vector, "vault_name")
        );
    }
}

#[test]
fn encrypted_files_are_those_of_the_vector_file_and_open() {
    // Arrange
    let vectors = vectors();
    let vault = opened(&vectors);
    let file_id = FileId::new(&mut Listed(bytes(&vectors, "file_id"))).expect("16 bytes");

    for vector in list(&vectors, "files") {
        let name = &vector["name"];
        let (length, chunk_size) = (
            number(vector, "plaintext_len"),
            number(vector, "chunk_size"),
        );
        let plaintext: Vec<u8> = (0..length).map(|at| (at % 251) as u8).collect();
        let mut parts: Vec<&[u8]> = plaintext.chunks(chunk_size as usize).collect();
        if parts.is_empty() {
            parts.push(&[]);
        }

        // Act
        let (mut encryptor, envelope) = begin_encrypt_with(
            &vault,
            &file_id,
            length.into(),
            chunk_size,
            &mut Listed::of(vector),
        )
        .expect("sizes within the format");
        let sealed: Vec<Vec<u8>> = parts
            .iter()
            .map(|part| encryptor.next_chunk(part).expect("the next chunk"))
            .collect();
        encryptor.finish().expect("the whole file");
        let read = FileEnvelope::from_json(text(vector, "client_meta")).expect("the envelope");
        let mut decryptor = begin_decrypt(&vault, &file_id, &read).expect("its own envelope");
        let mut opened = Vec::new();
        for part in &sealed {
            opened.extend(decryptor.next_chunk(part).expect("its own chunk"));
        }

        // Assert
        decryptor.finish().expect("the whole file");
        assert_eq!(envelope.to_json(), text(vector, "client_meta"), "{name}");
        let mut digest = Sha256::new();
        for part in &sealed {
            digest.update(part);
        }
        let digest = hex(&digest.finalize());
        assert_eq!(digest, text(vector, "ciphertext_sha256"), "{name}");
        assert!(opened == plaintext, "{name}");
    }
}

#[test]
fn encrypted_names_are_those_of_the_vector_file_and_open() {
    // Arrange
    let vectors = vectors();
    let vault = opened(&vectors);
    let id = bytes(&vectors, "file_id");

    // This crate writes no more names of version 1, but the vaults that exist are full of them.
    let old = list(&vectors, "names_v1").iter().map(|name| (name, false));
    let new = list(&vectors, "names").iter().map(|name| (name, true));
    for (vector, is_written) in old.chain(new) {
        let file_id = match vector["folder"].as_bool() {
            Some(true) => None,
            _ => Some(FileId::new(&mut Listed(id.clone())).expect("16 bytes")),
        };
        let kind = match file_id {
            None => EntryKind::Folder,
            Some(_) => EntryKind::File,
        };
        let name = text(vector, "text");

        // Act
        let sealed = seal_name(&vault, name, file_id.as_ref(), &mut Listed::of(vector));
        let opened = open_name(&vault, text(vector, "sealed"), kind);

        // Assert
        let label = &vector["name"];
        if is_written {
            assert_eq!(sealed.as_deref(), Ok(text(vector, "sealed")), "{label}");
        }
        let opened = opened.expect("its own name");
        assert_eq!(opened.name.as_str(), text(vector, "opened"), "{label}");
        assert_eq!(opened.file_id, file_id, "{label}");
    }
}
