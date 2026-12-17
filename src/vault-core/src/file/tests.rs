//! IT-19-2, -3, -7, -11 and -12: what an encrypted file gives back, and what it refuses.

use alloc::string::String;
use alloc::vec::Vec;

use super::envelope::ENVELOPE_LEN;
use super::*;
use crate::ParamField;
use crate::constants::*;
use crate::tests::{Seeded, seeded, vault};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod hostile;
mod tamper;

fn content(length: usize, seed: u8) -> Vec<u8> {
    let mut bytes = alloc::vec![0; length];
    blake3::Hasher::new_keyed(&[seed; 32])
        .finalize_xof()
        .fill(&mut bytes);
    bytes
}

/// One revision: the envelope and the ciphertext chunks.
struct Revision {
    envelope: FileEnvelope,
    chunks: Vec<Vec<u8>>,
}

fn encrypt(
    vault: &UnlockedVault,
    file_id: &FileId,
    plaintext: &[u8],
    chunk_size: u32,
    source: &mut Seeded,
) -> Revision {
    let length = plaintext.len() as u64;
    let (mut encryptor, envelope) =
        begin_encrypt_with(vault, file_id, length, chunk_size, source).expect("valid sizes");
    // `chunks` gives nothing for an empty file, which is one empty chunk.
    let parts = plaintext.chunks(chunk_size as usize);
    let chunks = parts
        .chain(plaintext.is_empty().then_some(&[][..]))
        .map(|part| {
            encryptor
                .next_chunk(part)
                .expect("a chunk of the right size")
        })
        .collect();
    encryptor.finish().expect("the whole length went through");
    Revision { envelope, chunks }
}

/// The plaintext up to the first error, and the outcome of the whole file.
fn decrypt<'a>(
    vault: &UnlockedVault,
    file_id: &FileId,
    envelope: &FileEnvelope,
    chunks: impl IntoIterator<Item = &'a Vec<u8>>,
) -> (Vec<u8>, Result<(), VaultError>) {
    let mut plaintext = Vec::new();
    let mut decryptor = match begin_decrypt(vault, file_id, envelope) {
        Ok(decryptor) => decryptor,
        Err(error) => return (plaintext, Err(error)),
    };
    for chunk in chunks {
        match decryptor.next_chunk(chunk) {
            Ok(part) => plaintext.extend(part),
            Err(error) => {
                assert_eq!(decryptor.finish(), Err(error), "an error must stay");
                return (plaintext, Err(error));
            }
        }
    }
    (plaintext, decryptor.finish())
}

#[test]
fn files_of_every_edge_size_give_their_content_back() {
    // Arrange
    let mut source = seeded(1);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");

    for chunk_size in [CHUNK_SIZE_MIN, CHUNK_SIZE_MAX] {
        let chunk = chunk_size as usize;
        let sizes = [
            (0, 1),
            (1, 1),
            (chunk - 1, 1),
            (chunk, 1),
            (chunk + 1, 2),
            (2 * chunk, 2),
            (16 * chunk, 16),
            (16 * chunk + 1, 17),
        ];
        for (length, chunks) in sizes {
            let plaintext = content(length, 2);

            // Act
            let revision = encrypt(&vault, &file_id, &plaintext, chunk_size, &mut source);
            let (opened, outcome) = decrypt(&vault, &file_id, &revision.envelope, &revision.chunks);

            // Assert
            assert_eq!(outcome, Ok(()), "{length} at {chunk_size}");
            assert!(opened == plaintext, "{length} at {chunk_size}");
            assert_eq!(revision.chunks.len(), chunks);
            let sent: usize = revision.chunks.iter().map(Vec::len).sum();
            assert_eq!(sent, length + 16 * chunks);
        }
    }
}

/// AT-19-1: what a person does with a vault, with the largest file it takes (AC-14).
#[cfg(feature = "passphrase-policy")]
#[test]
fn a_100_mib_file_opens_with_the_passphrase_and_with_the_recovery_key() {
    use crate::{KdfParams, Platform, create_vault, generate_passphrase, lock};
    use crate::{unlock, unlock_with_recovery};

    // Arrange
    let source = &mut seeded(3);
    let passphrase = generate_passphrase(source).expect("the seeded source never fails");
    let new = create_vault(&passphrase, "", KdfParams::default(), source).expect("a new vault");
    let file_id = FileId::new(source).expect("the seeded source never fails");
    let limit = DEFAULT_MAX_FILE_BYTES;
    let mut plaintext = content(1024 * 1024, 4);

    // Act
    let (mut encryptor, envelope) =
        begin_encrypt(&new.vault, &file_id, limit, limit, source).expect("a file at the limit");
    let mut before = blake3::Hasher::new();
    let mut sealed = Vec::new();
    for number in 0..100u8 {
        plaintext[0] = number;
        before.update(&plaintext);
        sealed.push(encryptor.next_chunk(&plaintext).expect("a full chunk"));
    }
    encryptor.finish().expect("the whole file");
    lock(new.vault);
    let opened = [
        unlock(&new.header_bytes, &passphrase, None, Platform::WebOrMobile),
        unlock_with_recovery(
            &new.header_bytes,
            &new.recovery_key,
            None,
            Platform::WebOrMobile,
        ),
    ];

    // Assert
    assert_eq!(envelope.plaintext_len(), limit);
    assert!(sealed[99][..plaintext.len()] != plaintext);
    for vault in opened {
        let vault = vault.expect("its own header");
        let mut decryptor = begin_decrypt(&vault, &file_id, &envelope).expect("its own envelope");
        let mut after = blake3::Hasher::new();
        for chunk in &sealed {
            assert_eq!(chunk.len(), decryptor.chunk_size() as usize);
            after.update(&decryptor.next_chunk(chunk).expect("an unchanged chunk"));
        }
        assert_eq!(decryptor.finish(), Ok(()));
        assert_eq!(before.finalize(), after.finalize());
        lock(vault);
    }
}

#[test]
fn a_file_above_the_callers_limit_is_refused() {
    // Arrange
    let mut source = seeded(5);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");
    let mib = 1024 * 1024;
    let mut begin = |length, limit| {
        begin_encrypt(&vault, &file_id, length, limit, &mut source)
            .map(|_| ())
            .err()
    };

    // Act
    let outcomes = [
        begin(104_857_600, DEFAULT_MAX_FILE_BYTES),
        begin(104_857_601, DEFAULT_MAX_FILE_BYTES),
        begin(101 * mib, 200 * mib),
        // More chunks than the stream can count.
        begin(u64::MAX, u64::MAX),
    ];

    // Assert
    let too_large = |limit| Some(VaultError::TooLarge { limit });
    assert_eq!(
        outcomes,
        [None, too_large(104_857_600), None, too_large(mib << 32)]
    );
}

#[test]
fn a_failing_random_source_starts_no_file() {
    // Arrange
    struct Failing(u32);
    impl RandomSource for Failing {
        fn fill(&mut self, _: &mut [u8]) -> Result<(), VaultError> {
            self.0 = self.0.checked_sub(1).ok_or(VaultError::Rng)?;
            Ok(())
        }
    }
    let mut source = seeded(13);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");

    // Act: the source gives 0 to 3 values. A file takes three.
    let outcomes = [0, 1, 2, 3].map(|values| {
        begin_encrypt(&vault, &file_id, 5, 5, &mut Failing(values))
            .map(|_| ())
            .err()
    });

    // Assert
    let rng = Some(VaultError::Rng);
    assert_eq!(outcomes, [rng, rng, rng, None]);
    assert_eq!(FileId::new(&mut Failing(0)), Err(VaultError::Rng));
}

#[test]
fn chunks_that_do_not_fit_the_declared_length_are_refused_and_end_the_stream() {
    // Arrange: lengths of the chunks given, the declared length, the first error.
    let mut source = seeded(6);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");
    let chunk = CHUNK_SIZE_MIN as usize;
    let cases: [(&[usize], usize, VaultError); 7] = [
        (&[chunk + 1], 2 * chunk, VaultError::ChunkSize),
        (&[chunk - 1], 2 * chunk, VaultError::ChunkSize),
        (&[chunk, chunk + 1], 2 * chunk, VaultError::ChunkSize),
        (&[chunk, 9], chunk + 10, VaultError::LengthMismatch),
        (&[chunk, 11], chunk + 10, VaultError::LengthMismatch),
        (&[chunk, 10, 1], chunk + 10, VaultError::LengthMismatch),
        (&[1], 0, VaultError::LengthMismatch),
    ];

    for (parts, declared, expected) in cases {
        let bytes = content(chunk + 1, 7);
        let (mut encryptor, _) = begin_encrypt_with(
            &vault,
            &file_id,
            declared as u64,
            CHUNK_SIZE_MIN,
            &mut source,
        )
        .expect("valid sizes");
        let (last, good) = parts.split_last().expect("at least one chunk");
        for part in good {
            encryptor
                .next_chunk(&bytes[..*part])
                .expect("a chunk before the wrong one");
        }

        // Act
        let wrong = encryptor.next_chunk(&bytes[..*last]);
        let later = encryptor.next_chunk(&bytes[..chunk]);

        // Assert
        assert_eq!((wrong, later), (Err(expected), Err(expected)), "{parts:?}");
        assert_eq!(encryptor.finish(), Err(expected));
    }
}

#[test]
fn a_file_that_stops_early_is_not_finished() {
    // Arrange
    let mut source = seeded(8);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");

    for (declared, given) in [(0, 0), (1, 0), (2 * CHUNK_SIZE_MIN as usize, 1)] {
        let (mut encryptor, _) = begin_encrypt_with(
            &vault,
            &file_id,
            declared as u64,
            CHUNK_SIZE_MIN,
            &mut source,
        )
        .expect("valid sizes");

        // Act
        for _ in 0..given {
            encryptor
                .next_chunk(&content(CHUNK_SIZE_MIN as usize, 9))
                .expect("a full chunk");
        }

        // Assert
        assert_eq!(encryptor.finish(), Err(VaultError::LengthMismatch));
    }
}

#[test]
fn the_envelope_keeps_its_bytes_through_json() {
    // Arrange
    let mut source = seeded(10);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");

    for length in [0, 1, DEFAULT_MAX_FILE_BYTES] {
        let (_, envelope) = begin_encrypt(
            &vault,
            &file_id,
            length,
            DEFAULT_MAX_FILE_BYTES,
            &mut source,
        )
        .expect("valid sizes");

        // Act
        let json = envelope.to_json();
        // As PostgreSQL's `jsonb` gives it back, and as another server might.
        let stored = json.replace("\":\"", "\": \"");
        let spaced = json
            .replace('{', " {\n\t")
            .replace(':', " : ")
            .replace('}', "\r\n} ");

        // Assert
        assert_eq!((json.len(), stored.len()), (181, 182));
        for text in [&json, &stored, &spaced] {
            let read = FileEnvelope::from_json(text).expect("the same envelope");
            assert_eq!(read.to_bytes(), envelope.to_bytes(), "{text}");
        }
    }
}

#[test]
fn malformed_envelopes_are_refused() {
    // Arrange
    let mut source = seeded(11);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");
    let (_, envelope) = begin_encrypt(&vault, &file_id, 5, 5, &mut source).expect("valid sizes");
    let json = envelope.to_json();
    let refused = [
        String::new(),
        String::from("{}"),
        String::from("null"),
        String::from("{\"vault_envelope\":\"\"}"),
        json.replace("vault_envelope", "vault_envelop"),
        json.replace("\"}", "\",\"device\":\"x\"}"),
        json.replace("\"}", "=\"}"),
        json.replace("\"}", "AAAA\"}"),
        json[..json.len() - 1].into(),
        json.replacen('A', "\\u0041", 1),
    ];

    for text in refused {
        // Act
        let outcome = FileEnvelope::from_json(&text).err();

        // Assert
        assert_eq!(outcome, Some(VaultError::HeaderMalformed), "{text}");
    }
}

/// AZ-4011 AC-6: the sizes are checked when the envelope is read, before any key is used.
#[test]
fn the_version_and_the_chunk_size_of_an_envelope_are_checked_when_it_is_read() {
    // Arrange
    let mut source = seeded(12);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");
    let (_, envelope) = begin_encrypt(&vault, &file_id, 5, 5, &mut source).expect("valid sizes");
    let genuine = envelope.to_bytes();
    let with = |offset: usize, value: &[u8]| {
        let mut bytes = genuine;
        bytes[offset..offset + value.len()].copy_from_slice(value);
        FileEnvelope::from_bytes(&bytes).err()
    };
    let out_of_bounds = Some(VaultError::ParamsOutOfBounds {
        field: ParamField::ChunkSize,
    });

    // Act
    let versions = [0u8, 2, 255].map(|version| with(0, &[version]));
    let sizes = [0, 65_535, 65_536, 4_194_304, 4_194_305, u32::MAX]
        .map(|size| with(17, &size.to_be_bytes()));
    let endless = with(21, &u64::MAX.to_be_bytes());
    let lengths = [ENVELOPE_LEN - 1, 1, 0].map(|length| {
        FileEnvelope::from_bytes(&genuine[..length])
            .map(|_| ())
            .err()
    });

    // Assert
    assert_eq!(versions, [Some(VaultError::UnknownVersion); 3]);
    assert_eq!(
        sizes,
        [
            out_of_bounds,
            out_of_bounds,
            None,
            None,
            out_of_bounds,
            out_of_bounds
        ]
    );
    assert_eq!(
        endless,
        Some(VaultError::TooLarge {
            limit: (1024 * 1024) << 32
        })
    );
    assert_eq!(lengths, [Some(VaultError::HeaderMalformed); 3]);
}
