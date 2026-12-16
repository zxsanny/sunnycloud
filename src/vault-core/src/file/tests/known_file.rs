//! One encrypted file made outside this crate from `vault_format.md`, by the script that also made
//! `create::tests::known_header` (`_docs/03_implementation/spikes/AZ-4010_known_vault.py`).

use super::*;
use crate::KnownVault;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const ENVELOPE: &str = "{\"vault_envelope\":\"AdDR0tPU1dbX2Nna29zd3t8AAQAAAAAAAAABAAUgISIjJCUmJygpKissLS4vMDEyMzQ1\
Njc4OTo7PD0-P0BBQkNERUZHSElKuijTZtkA3MRIOubhpENXtvm1vASFqThIfLkmvlSBA_juaEMrjeQcU1aDmbYOcIuJ\"}";
const STREAM_BLAKE3: &str = "3acf21b07a82a9ec87f83fc68a6eed9da9a0f094efd7b9fc094d7b6ede90e18e";

/// Random bytes that count up.
struct Replay(u8);

impl RandomSource for Replay {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        for byte in dest {
            *byte = self.0;
            self.0 = self.0.wrapping_add(1);
        }
        Ok(())
    }
}

#[test]
fn an_encrypted_file_is_byte_for_byte_that_of_the_written_format() {
    // Arrange
    let mut known = Replay(0);
    let vault = UnlockedVault {
        known: KnownVault {
            vault_id: random(&mut known).expect("this source never fails"),
            generation: 1,
            seal: [0; 32],
        },
        key: Key::random(&mut known).expect("this source never fails"),
        name: Zeroizing::new(String::new()),
    };
    let file_id = FileId::new(&mut Replay(0xD0)).expect("this source never fails");
    let plaintext: Vec<u8> = (0..CHUNK_SIZE_MIN + 5).map(|i| (i % 251) as u8).collect();

    // Act
    let (mut encryptor, envelope) = begin_encrypt_with(
        &vault,
        &file_id,
        plaintext.len() as u64,
        CHUNK_SIZE_MIN,
        &mut Replay(0),
    )
    .expect("valid sizes");
    let mut stream = blake3::Hasher::new();
    for part in plaintext.chunks(CHUNK_SIZE_MIN as usize) {
        stream.update(
            &encryptor
                .next_chunk(part)
                .expect("a chunk of the right size"),
        );
    }

    // Assert
    assert_eq!(encryptor.finish(), Ok(()));
    assert_eq!(envelope.to_json(), ENVELOPE);
    assert_eq!(stream.finalize().to_hex().as_str(), STREAM_BLAKE3);
}
