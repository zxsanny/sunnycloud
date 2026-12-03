//! Native leg of the vector gate (AC-2, AC-3, AC-6): the vector file against `sync-core-proto` native,
//! and the adapter's own Rust (`sync_core_wasm::pure`) against the same file.
//!
//! `SYNC_CORE_VECTORS=<path>` points the runner at another copy (the gate's seeded-difference test).

#[path = "common/vector_file.rs"]
mod vector_file;

use sync_core_wasm::{ExportError, pure};
use vector_file::{Case, check, fill_test_bytes, hash32, hex, parse, unhex};

const MIB: u64 = 1024 * 1024;

fn vector_path() -> String {
    std::env::var("SYNC_CORE_VECTORS").unwrap_or_else(|_unset| {
        format!(
            "{}/{}",
            env!("CARGO_MANIFEST_DIR"),
            vector_file::DEFAULT_PATH
        )
    })
}

fn vector_text() -> String {
    let path = vector_path();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read vector file {path}: {e}"))
}

#[test]
fn vector_file_matches_native() {
    // Arrange
    let cases = parse(&vector_text()).expect("vector file parses");

    // Act
    let diffs = check(&cases);

    // Assert
    for diff in &diffs {
        eprintln!("DIFF native {diff}");
    }
    assert!(
        diffs.is_empty(),
        "{} difference(s) against native: {diffs:#?}",
        diffs.len()
    );
}

/// The adapter's Rust built natively gives the file's bytes too (the WASM legs run the same code).
#[test]
fn adapter_functions_match_the_vector_file() {
    // Arrange
    let cases = parse(&vector_text()).expect("vector file parses");
    let mut diffs = Vec::new();
    let mut block = vec![0u8; sync_core_proto::BLOCK_SIZE];

    // Act
    for case in &cases {
        match case {
            Case::File {
                name,
                length,
                file_hash,
                blocks,
            } if *length <= 6 * MIB => {
                let mut hashes = Vec::new();
                for (k, want) in blocks.iter().enumerate() {
                    let offset = k as u64 * sync_core_proto::BLOCK_SIZE as u64;
                    let len = (*length - offset).min(sync_core_proto::BLOCK_SIZE as u64) as usize;
                    fill_test_bytes(&mut block[..len], offset);
                    let got = pure::hash_block(&block[..len]).expect("block fits");
                    if hex(&got) != *want {
                        diffs.push(format!("file {name}: block {k}"));
                    }
                    hashes.extend_from_slice(&got);
                }
                let file = pure::rollup(&hashes).expect("whole hashes");
                if hex(&file) != *file_hash {
                    diffs.push(format!("file {name}: file hash"));
                }
            }
            Case::Oversize { name, length } => {
                let data = vec![0u8; *length as usize];
                if pure::hash_block(&data) != Err(ExportError::BlockTooLarge) {
                    diffs.push(format!("oversize {name}"));
                }
            }
            Case::ClientKey {
                name,
                device,
                asset,
                file_hash,
                key,
            } => {
                let hash = hash32(file_hash).expect("hash hex");
                match pure::client_key_for_mobile(device, asset, hash.as_bytes()) {
                    Ok(got) if got.to_string() == *key => {}
                    other => diffs.push(format!("client_key {name}: {other:?}")),
                }
            }
            Case::CommitId {
                name,
                unix_ms,
                random,
                id,
            } => {
                let random = unhex(random).expect("random hex");
                match pure::new_commit_id(*unix_ms as f64, &random) {
                    Ok(got) if got.to_string() == *id => {}
                    other => diffs.push(format!("commit_id {name}: {other:?}")),
                }
            }
            Case::File { .. } | Case::Planner(_) => {}
        }
    }

    // Assert
    assert!(diffs.is_empty(), "adapter differs: {diffs:#?}");
}
