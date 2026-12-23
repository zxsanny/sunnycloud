//! The exports as the Worker calls them: what JavaScript gets for an error, what happens to the random bytes, and the
//! memory cap of this platform (AZ-4013). The crate's own tests run in the same engine.
#![cfg(target_arch = "wasm32")]

use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::ParamField;

const PASSPHRASE: &str = "correct horse battery staple wagon";
const LIMIT: u64 = 100 << 20;

#[wasm_bindgen(inline_js = "export function described(error) { \
    return error instanceof Error ? `${error.name} ${JSON.stringify(error)}` : `not an Error: ${error}`; }")]
extern "C" {
    fn described(error: &JsValue) -> String;
}

fn random(seed: u8) -> Vec<u8> {
    let mut bytes = alloc::vec![0; random_len() as usize];
    blake3::Hasher::new_keyed(&[seed; 32])
        .finalize_xof()
        .fill(&mut bytes);
    bytes
}

fn created(seed: u8) -> CreatedVault {
    create_vault(PASSPHRASE.to_string(), "Papers", &mut random(seed)).expect("a valid passphrase")
}

/// Passes `input` through `stream` in chunks.
fn pass(stream: &FileStream, input: &[u8]) -> Result<Vec<u8>, VaultError> {
    let mut output = Vec::new();
    for chunk in input
        .chunks(stream.chunk_size() as usize)
        .chain(input.is_empty().then_some(input))
    {
        output.extend(stream.next_chunk(chunk.to_vec())?);
    }
    stream.finish()?;
    Ok(output)
}

#[test]
fn errors_arrive_as_named_errors_with_their_fields() {
    // Arrange
    let cases = [
        (VaultError::Closed, r#"Closed {"name":"Closed"}"#),
        (
            VaultError::ParamsOutOfBounds {
                field: ParamField::MCost,
            },
            r#"ParamsOutOfBounds {"name":"ParamsOutOfBounds","field":"m_cost"}"#,
        ),
        (
            VaultError::HeaderRolledBack { seen: 1, pinned: 2 },
            r#"HeaderRolledBack {"name":"HeaderRolledBack","seen":1,"pinned":2}"#,
        ),
        (
            VaultError::TooLarge { limit: 256 },
            r#"TooLarge {"name":"TooLarge","limit":256}"#,
        ),
        (
            VaultError::ChunkAuthFailed { index: 7 },
            r#"ChunkAuthFailed {"name":"ChunkAuthFailed","index":7}"#,
        ),
    ];

    for (error, expected) in cases {
        // Act
        let thrown = JsValue::from(error);

        // Assert
        assert_eq!(described(&thrown), expected);
    }
}

#[test]
fn random_bytes_are_used_once() {
    // Arrange
    let mut bytes = random(50);
    let mut short = random(51)[..15].to_vec();

    // Act
    let first = new_file_id(&mut bytes);
    let again = new_file_id(&mut bytes);
    let too_few = new_file_id(&mut short);

    // Assert
    assert!(first.is_ok());
    assert!(bytes.iter().all(|byte| *byte == 0), "wiped");
    assert_eq!(again.err(), Some(VaultError::Rng), "an array used before");
    assert_eq!(too_few.err(), Some(VaultError::Rng));
}

#[test]
fn a_vault_works_through_the_exports() {
    // Arrange
    let new = created(52);
    let known = new.vault.known().expect("an open vault");
    let vault = unlock(
        &new.header_bytes,
        PASSPHRASE.to_string(),
        Some(known.clone()),
    )
    .expect("the same passphrase");
    let chunk = 1 << 20;

    for size in [0, 1, chunk - 1, chunk, chunk + 1, 2 * chunk] {
        let content = alloc::vec![7u8; size];
        let id = new_file_id(&mut random(53)).expect("random bytes");

        // Act
        let name = vault.seal_file_name("Звіт.pdf", &id, &mut random(54));
        let stream = vault
            .begin_encrypt(&id, size as u64, LIMIT, &mut random(55))
            .expect("within the limit");
        let sealed = pass(&stream, &content).expect("the declared length");
        let listed = new
            .vault
            .open_name(&name.expect("a short name"), EntryKind::File)
            .expect("its own name");
        let read = |sealed: &[u8]| {
            let id = listed.file_id.expect("a file has an id");
            pass(&vault.begin_decrypt(&id, stream.envelope())?, sealed)
        };

        // Assert
        assert_eq!(listed.name, "Звіт.pdf");
        assert_eq!(read(&sealed), Ok(content));
        let mut altered = sealed.clone();
        altered[size / 2] ^= 1;
        let index = (size / 2 / (chunk + 16)) as u32;
        assert_eq!(read(&altered), Err(VaultError::ChunkAuthFailed { index }));
        assert_eq!(
            read(&sealed[..sealed.len() - 1]),
            Err(VaultError::Truncated)
        );
    }
    let changed = vault
        .rewrap_header(
            &new.header_bytes,
            "another horse battery staple wagon".to_string(),
            Some(known),
            &mut random(56),
        )
        .expect("a valid change");
    let older = unlock(
        &new.header_bytes,
        PASSPHRASE.to_string(),
        Some(changed.known),
    );
    let rolled_back = VaultError::HeaderRolledBack { seen: 1, pinned: 2 };
    assert_eq!(older.err(), Some(rolled_back));
    let recovered = unlock_with_recovery(&changed.header_bytes, new.recovery_key.clone(), None);
    assert_eq!(
        recovered.and_then(|vault| vault.name()),
        Ok("Papers".to_string())
    );
}

/// Owner decision D48: 128 MiB at most here. The costs of a genuine header are changed, so the one that is allowed
/// runs the derivation and then does not open.
#[test]
fn a_header_may_ask_for_128_mib_and_no_more() {
    // Arrange
    let header = created(57).header_bytes;
    let asking = |m_cost_kib: u32| {
        let mut header = header.clone();
        header[25..29].copy_from_slice(&m_cost_kib.to_be_bytes());
        unlock(&header, PASSPHRASE.to_string(), None).err()
    };

    // Act
    let outcomes = [asking(131_072), asking(131_073)];

    // Assert
    let field = ParamField::MCost;
    assert_eq!(
        outcomes,
        [
            Some(VaultError::WrongPassphraseOrTampered),
            Some(VaultError::ParamsOutOfBounds { field }),
        ]
    );
}
