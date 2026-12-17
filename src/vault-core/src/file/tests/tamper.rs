//! IT-19-3, IT-19-7 and IT-19-11: altered, cut, reordered and swapped content.

use super::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const CHUNK: usize = CHUNK_SIZE_MIN as usize;

#[test]
fn altered_streams_fail_at_the_first_wrong_chunk_and_never_finish() {
    // Arrange: 17 full chunks, so that no case is caught by a length alone.
    let mut source = seeded(20);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");
    let plaintext = content(17 * CHUNK, 21);
    let Revision { envelope, chunks } =
        encrypt(&vault, &file_id, &plaintext, CHUNK_SIZE_MIN, &mut source);
    let other = encrypt(&vault, &file_id, &plaintext, CHUNK_SIZE_MIN, &mut source);
    let failed = |index: usize| VaultError::ChunkAuthFailed {
        index: index as u32,
    };
    let mut cases: Vec<(String, Vec<Vec<u8>>, usize, VaultError)> = Vec::new();
    let mut case = |name: String, first: usize, error, change: &dyn Fn(&mut Vec<Vec<u8>>)| {
        let mut changed = chunks.clone();
        change(&mut changed);
        cases.push((name, changed, first, error));
    };
    for i in 0..17 {
        for place in [0, CHUNK / 2, CHUNK + 15] {
            case(alloc::format!("flip {i} {place}"), i, failed(i), &|c| {
                c[i][place] ^= 1;
            });
        }
        for j in i + 1..17 {
            case(alloc::format!("swap {i} {j}"), i, failed(i), &|c| {
                c.swap(i, j)
            });
        }
        case(alloc::format!("foreign {i}"), i, failed(i), &|c| {
            c[i] = other.chunks[i].clone();
        });
        // Without the last chunk the rest is genuine, so only the end shows it.
        let (error, duplicate) = if i == 16 {
            (VaultError::Truncated, VaultError::TrailingData)
        } else {
            (failed(i), failed(i + 1))
        };
        case(alloc::format!("drop {i}"), i, error, &|c| {
            c.remove(i);
        });
        case(alloc::format!("duplicate {i}"), i + 1, duplicate, &|c| {
            c.insert(i, c[i].clone());
        });
    }
    case("last byte gone".into(), 16, VaultError::Truncated, &|c| {
        c[16].pop();
    });
    case("one byte more".into(), 16, VaultError::TrailingData, &|c| {
        c[16].push(0);
    });
    case(
        "a byte as a chunk".into(),
        17,
        VaultError::TrailingData,
        &|c| {
            c.push(alloc::vec![0]);
        },
    );
    // What the encryptor would write if the file went on.
    let opened = begin_decrypt(&vault, &file_id, &envelope).expect("its own envelope");
    let payload = Payload {
        msg: &plaintext[..CHUNK],
        aad: &opened.0.binding,
    };
    let next = opened
        .0
        .stream
        .encrypt(17, true, payload)
        .expect("a full chunk");
    case(
        "a genuine next chunk".into(),
        17,
        VaultError::TrailingData,
        &|c| {
            c.push(next.clone());
        },
    );
    case("a longer chunk".into(), 3, VaultError::ChunkSize, &|c| {
        c[3].push(0);
    });
    case("nothing at all".into(), 0, VaultError::Truncated, &|c| {
        c.clear()
    });
    case("an empty chunk".into(), 3, VaultError::Truncated, &|c| {
        c[3].clear()
    });

    for (name, changed, first, error) in &cases {
        // Act
        let (opened, outcome) = decrypt(&vault, &file_id, &envelope, changed);

        // Assert
        assert_eq!(outcome, Err(*error), "{name}");
        assert!(opened == plaintext[..first * CHUNK], "{name}");
    }
    assert_eq!(cases.len(), 17 * 3 + 136 + 17 * 3 + 7);
}

/// Chunks made with the genuine key and the wrong last-chunk flag, as a faulty client would.
#[test]
fn a_wrong_last_chunk_flag_is_refused() {
    // Arrange
    let mut source = seeded(22);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");
    let plaintext = content(2 * CHUNK, 23);
    let (encryptor, envelope) = begin_encrypt_with(
        &vault,
        &file_id,
        plaintext.len() as u64,
        CHUNK_SIZE_MIN,
        &mut source,
    )
    .expect("valid sizes");
    let sealed = |index: u32, last: bool| {
        let payload = Payload {
            msg: &plaintext[index as usize * CHUNK..][..CHUNK],
            aad: &encryptor.0.binding,
        };
        let chunk = encryptor.0.stream.encrypt(index, last, payload);
        chunk.expect("a full chunk")
    };
    let open = |chunks: [Vec<u8>; 2]| decrypt(&vault, &file_id, &envelope, &chunks).1;

    // Act
    let outcomes = [
        open([sealed(0, false), sealed(1, true)]),
        open([sealed(0, true), sealed(1, true)]),
        open([sealed(0, false), sealed(1, false)]),
    ];

    // Assert
    let failed = |index| Err(VaultError::ChunkAuthFailed { index });
    assert_eq!(outcomes, [Ok(()), failed(0), failed(1)]);
}

/// Everything in the envelope that the wrapped key does not bind is bound by every chunk.
#[test]
fn a_changed_envelope_does_not_open_the_file() {
    // Arrange
    let mut source = seeded(24);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");
    let plaintext = content(2 * CHUNK, 25);
    let revision = encrypt(&vault, &file_id, &plaintext, CHUNK_SIZE_MIN, &mut source);
    let genuine = revision.envelope.to_bytes();

    for offset in 0..ENVELOPE_LEN {
        for flip in [0x01, 0xFF] {
            let mut changed = genuine;
            changed[offset] ^= flip;

            // Act
            let outcome = FileEnvelope::from_bytes(&changed)
                .map(|envelope| decrypt(&vault, &file_id, &envelope, &revision.chunks));

            // Assert
            if let Ok((opened, outcome)) = outcome {
                assert!(outcome.is_err(), "offset {offset}");
                assert!(opened.is_empty(), "offset {offset}");
            }
        }
    }
}

/// AZ-4011 AC-3: every revision has its own key, so its content opens only with its own envelope.
#[test]
fn a_thousand_revisions_of_one_file_open_only_with_their_own_envelope() {
    // Arrange
    let mut source = seeded(26);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");

    // Act
    let revisions: Vec<Revision> = (0..1000)
        .map(|_| {
            encrypt(
                &vault,
                &file_id,
                b"the same text",
                CHUNK_SIZE_MIN,
                &mut source,
            )
        })
        .collect();

    // Assert
    let first = |revision: &Revision| revision.chunks[0].clone();
    let distinct: alloc::collections::BTreeSet<_> = revisions.iter().map(first).collect();
    let prefixes: alloc::collections::BTreeSet<_> = revisions
        .iter()
        .map(|revision| revision.envelope.header.nonce_prefix)
        .collect();
    let keys: alloc::collections::BTreeSet<_> = revisions
        .iter()
        .map(|revision| {
            let mut key = Key::zeroed();
            let binding = key_binding(&vault.known.vault_id, &file_id);
            let wrapped = &revision.envelope.wrapped_key;
            open(&vault.key, &binding, wrapped, key.bytes_mut()).expect("a genuine wrap");
            *key.bytes()
        })
        .collect();
    assert_eq!(
        (distinct.len(), prefixes.len(), keys.len()),
        (1000, 1000, 1000)
    );
    for (place, revision) in revisions.iter().enumerate() {
        let other = &revisions[(place * 7 + 1 + place / 3) % 1000];
        let own = decrypt(&vault, &file_id, &revision.envelope, &revision.chunks);
        assert_eq!(own, (b"the same text".to_vec(), Ok(())));
        if !core::ptr::eq(other, revision) {
            let crossed = decrypt(&vault, &file_id, &other.envelope, &revision.chunks);
            let failed = VaultError::ChunkAuthFailed { index: 0 };
            assert_eq!(crossed, (Vec::new(), Err(failed)), "{place}");
        }
    }
}

/// AZ-4011 AC-4 and AC-7, AC-60: 1,000 swaps between 15 files of 3 vaults. The client always asks for the id it
/// expects, so a whole envelope and content of another file is refused too.
#[test]
fn a_thousand_swaps_between_files_and_vaults_are_refused() {
    // Arrange
    let mut source = seeded(27);
    let vaults = [(); 3].map(|()| vault(&mut source));
    let files: Vec<(usize, FileId, Revision)> = (0..15)
        .map(|number| {
            let id = FileId::new(&mut source).expect("the seeded source never fails");
            let text = content(100, number as u8);
            let vault = &vaults[number % 3];
            let revision = encrypt(vault, &id, &text, CHUNK_SIZE_MIN, &mut source);
            (number % 3, id, revision)
        })
        .collect();
    let foreign_key = Err(VaultError::WrappedKeyRejected);
    let foreign_content = Err(VaultError::ChunkAuthFailed { index: 0 });
    // In the order of `outcomes` below.
    let expected = [
        foreign_key,
        foreign_content,
        foreign_key,
        foreign_key,
        foreign_key,
    ];
    let mut swaps = 0;

    for (place, (home, id, own)) in files.iter().enumerate() {
        for (other_place, (_, _, other)) in files.iter().enumerate() {
            if place == other_place {
                let moved = decrypt(&vaults[*home], id, &own.envelope, &own.chunks);
                assert_eq!(moved.1, Ok(()), "a move changes nothing in the envelope");
                continue;
            }
            let mut mixed = own.envelope.to_bytes();
            mixed[48..].copy_from_slice(&other.envelope.to_bytes()[48..]);
            // The other file's envelope relabelled with the expected id.
            let mut relabelled = other.envelope.to_bytes();
            relabelled[1..17].copy_from_slice(&id.0);
            let parse = |bytes: &[u8]| FileEnvelope::from_bytes(bytes).expect("a valid layout");

            // Act
            let outcomes = [
                decrypt(&vaults[*home], id, &other.envelope, &other.chunks),
                decrypt(&vaults[*home], id, &own.envelope, &other.chunks),
                decrypt(&vaults[*home], id, &other.envelope, &own.chunks),
                decrypt(&vaults[*home], id, &parse(&mixed), &own.chunks),
                decrypt(&vaults[*home], id, &parse(&relabelled), &other.chunks),
            ];

            // Assert
            for (kind, (opened, outcome)) in outcomes.into_iter().enumerate() {
                assert_eq!(outcome, expected[kind], "{place} {other_place} {kind}");
                assert!(opened.is_empty());
                swaps += 1;
            }
        }
        let elsewhere = &vaults[(home + 1) % 3];
        let outcome = decrypt(elsewhere, id, &own.envelope, &own.chunks).1;
        assert_eq!(outcome, Err(VaultError::WrappedKeyRejected));
    }
    assert!(swaps >= 1000, "{swaps}");
}
