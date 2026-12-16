//! AZ-4012 AC-3: no key is left in the memory of the process once a vault is locked or dropped. It searches all the
//! writable memory, so it also sees what a moved value left on the stack and what a freed block still holds. Its own
//! test binary with a single test, because no other code may run while it reads.
#![cfg(all(target_os = "linux", feature = "passphrase-policy"))]

use std::fs::{File, read_to_string};
use std::hint::black_box;
use std::os::unix::fs::FileExt;

use vault_core::{
    EntryKind, FileId, KdfParams, Platform, RandomSource, UnlockedVault, VaultError, begin_decrypt,
    begin_encrypt, create_vault, lock, open_name, rewrap_header, seal_name, unlock,
    unlock_with_recovery,
};

/// A key with every byte XORed with [`MASK`]. The test never holds a key itself: it would find its own copy.
type Masked = [u8; 32];
const MASK: u8 = 0xA5;

// Made outside the crate by `_docs/03_implementation/spikes/AZ-4012_known_keys.py`.
const CONTROL: Masked = [
    0x06, 0x5b, 0x70, 0x15, 0xa2, 0x47, 0x1c, 0xb1, 0x49, 0xe0, 0xbb, 0x52, 0xf5, 0x8c, 0x27, 0xfe,
    0x91, 0x28, 0xc3, 0x1a, 0x3d, 0xd4, 0x6f, 0x06, 0xd8, 0x81, 0xee, 0x57, 0xbc, 0xe5, 0x42, 0xab,
];
const VAULT_KEY: Masked = [
    0x0b, 0xf6, 0x59, 0x04, 0xef, 0x4a, 0x3d, 0x98, 0x43, 0x2e, 0x91, 0x7c, 0x27, 0x82, 0x75, 0xd0,
    0xba, 0x67, 0xcc, 0xb1, 0x1e, 0xfb, 0xa0, 0x15, 0xf2, 0x5f, 0x04, 0xe9, 0x56, 0x33, 0x98, 0x4d,
];
const FILE_KEY: Masked = [
    0xe5, 0x44, 0x3f, 0x96, 0x49, 0xd8, 0x93, 0x6a, 0x2c, 0x8d, 0x1a, 0xd3, 0xa8, 0x69, 0xc6, 0xbf,
    0x14, 0xf5, 0xa2, 0x3b, 0xf0, 0x51, 0x0e, 0xe7, 0x5f, 0x32, 0x95, 0x40, 0xdb, 0x9e, 0x71, 0x2c,
];
const RECOVERY_KEY: Masked = [
    0x35, 0x94, 0x7f, 0x26, 0x89, 0x68, 0xd3, 0xba, 0x6d, 0xcc, 0xb7, 0x1e, 0xc1, 0xa0, 0x0b, 0xf2,
    0xa4, 0x05, 0xe2, 0x4b, 0x30, 0xe1, 0x4e, 0x37, 0x9c, 0x7d, 0xda, 0x83, 0x68, 0xd9, 0x86, 0x6f,
];
const PASSPHRASE_KEY: Masked = [
    0x65, 0x7c, 0x06, 0x55, 0xac, 0x16, 0xd0, 0x6b, 0xff, 0xcd, 0xff, 0x0e, 0x44, 0x3a, 0x56, 0x95,
    0x3b, 0x75, 0xd6, 0x5a, 0xfa, 0xb5, 0x16, 0x42, 0xba, 0x84, 0xf5, 0x5b, 0x74, 0xaa, 0xe3, 0x81,
];
const RECOVERY_WRAPPING_KEY: Masked = [
    0x92, 0x31, 0xfb, 0x7f, 0x93, 0x37, 0xe8, 0x9d, 0x12, 0x2f, 0xec, 0xae, 0xb9, 0xe8, 0x67, 0xf4,
    0x67, 0xad, 0xed, 0xe5, 0x81, 0x29, 0x7a, 0x09, 0xdc, 0x24, 0x79, 0xd3, 0x1f, 0x47, 0xe6, 0xcb,
];
const SEAL_KEY: Masked = [
    0xf3, 0xcc, 0x3c, 0x68, 0x53, 0x64, 0xdb, 0xc1, 0x1d, 0x3f, 0xd8, 0x93, 0xa8, 0x61, 0xdb, 0x5f,
    0x3c, 0x34, 0x1d, 0xda, 0x77, 0x7e, 0xc4, 0x1c, 0x9a, 0x73, 0x46, 0xdf, 0x00, 0xea, 0x33, 0x72,
];
const FILE_CIPHER_KEY: Masked = [
    0xc1, 0x95, 0x75, 0x79, 0x99, 0xf7, 0xc5, 0x3c, 0xb4, 0xd0, 0xfa, 0xc3, 0xac, 0x02, 0xf3, 0x79,
    0x6f, 0xfc, 0xa0, 0xc5, 0xa0, 0x3a, 0x58, 0x20, 0x98, 0xeb, 0x70, 0x32, 0xe9, 0x75, 0xb5, 0x38,
];
const WRAP_CIPHER_KEY: Masked = [
    0x67, 0x83, 0x43, 0x66, 0x08, 0x6e, 0x52, 0xc3, 0xc7, 0xae, 0xcd, 0x27, 0x47, 0x46, 0x59, 0xa4,
    0xcc, 0x3c, 0x6d, 0xf4, 0xf3, 0x8f, 0x82, 0x00, 0xb8, 0x93, 0x52, 0x92, 0xcf, 0x34, 0x16, 0x41,
];
const NAMES_KEY: Masked = [
    0x07, 0x23, 0xc6, 0x13, 0x71, 0xfb, 0xbe, 0xd4, 0xce, 0x46, 0xda, 0xcc, 0x6d, 0xd0, 0x4b, 0xa1,
    0x0d, 0x61, 0xd0, 0xe1, 0xb3, 0xc0, 0x2c, 0xa6, 0x4d, 0x37, 0x5f, 0x7a, 0xaa, 0x43, 0xd2, 0x19,
];
const NAME_CIPHER_KEY: Masked = [
    0x1c, 0xa5, 0xab, 0x29, 0xaf, 0x69, 0x95, 0x9f, 0xee, 0x19, 0xd3, 0x3c, 0xf3, 0xd9, 0xd7, 0x83,
    0x27, 0x38, 0x7c, 0xc8, 0x20, 0xe3, 0x45, 0x05, 0x7d, 0x22, 0x2a, 0xcd, 0xff, 0xc3, 0x1e, 0x42,
];

const SECRETS: [Masked; 10] = [
    VAULT_KEY,
    FILE_KEY,
    RECOVERY_KEY,
    PASSPHRASE_KEY,
    RECOVERY_WRAPPING_KEY,
    SEAL_KEY,
    FILE_CIPHER_KEY,
    WRAP_CIPHER_KEY,
    NAMES_KEY,
    NAME_CIPHER_KEY,
];
const PASSPHRASE: &str = "correct horse battery staple wagon";

/// Known random bytes, so that every key is known.
struct Known(u32);

impl RandomSource for Known {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        for byte in dest {
            *byte = ((self.0 * 167) ^ (self.0 >> 4)).wrapping_add(61) as u8;
            self.0 += 1;
        }
        Ok(())
    }
}

const PAGE: usize = 4096;
/// A quarter of a key counts as found: freeing a block overwrites its first 16 bytes and leaves the rest.
const PART: usize = 8;

/// The writable memory of this process. The buffer lives as long as the test: a freed one would hold what was read.
struct Memory {
    file: File,
    buffer: Box<[u8; PAGE + PART - 1]>,
}

impl Memory {
    /// How many quarters of each key lie in memory.
    fn count<const N: usize>(&mut self, keys: [Masked; N]) -> [usize; N] {
        let mut first_bytes = [false; 256];
        for part in keys.iter().flat_map(|key| key.chunks_exact(PART)) {
            first_bytes[usize::from(part[0] ^ MASK)] = true;
        }
        let own = self.buffer.as_ptr() as u64;
        let own = own..own + self.buffer.len() as u64;
        let mut found = [0; N];
        for (start, end) in writable_regions() {
            for page in (start..end).step_by(PAGE) {
                // Some bytes early, for a part that lies across two pages.
                let from = page.saturating_sub(PART as u64 - 1).max(start);
                let read = &mut self.buffer[..(page - from) as usize + PAGE];
                // A page that was never used cannot be read; the next one may hold a key.
                if self.file.read_exact_at(read, from).is_err() {
                    continue;
                }
                for (place, byte) in read[..=read.len() - PART].iter().enumerate() {
                    if !first_bytes[usize::from(*byte)] || own.contains(&(from + place as u64)) {
                        continue;
                    }
                    for (key, found) in keys.iter().zip(&mut found) {
                        *found += usize::from(is_part(&read[place..place + PART], key));
                    }
                }
            }
        }
        found
    }
}

/// Start and end of every writable part of this process's memory.
fn writable_regions() -> Vec<(u64, u64)> {
    let address = |text| u64::from_str_radix(text, 16).expect("a hexadecimal address");
    read_to_string("/proc/self/maps")
        .expect("the memory map")
        .lines()
        .filter_map(|line| {
            let (range, rest) = line.split_once(' ')?;
            let (start, end) = range.split_once('-')?;
            rest.starts_with("rw")
                .then(|| (address(start), address(end)))
        })
        .collect()
}

fn is_part(window: &[u8], key: &Masked) -> bool {
    key.chunks_exact(PART).any(|part| {
        part.iter()
            .zip(window)
            .all(|(masked, byte)| byte ^ MASK == *masked)
    })
}

#[test]
fn no_key_is_left_in_memory_after_a_vault_is_locked_or_dropped() {
    // Arrange: the search finds a key that is there on purpose.
    let mut memory = Memory {
        file: File::open("/proc/self/mem").expect("the memory of this process"),
        buffer: Box::new([0; PAGE + PART - 1]),
    };
    let left_here = black_box(CONTROL.map(|byte| byte ^ MASK));
    let control = memory.count([CONTROL]);
    assert!(control[0] >= 4, "the search is blind: {control:?}");
    black_box(&left_here);

    for (way, close) in [
        ("locked", lock as fn(UnlockedVault)),
        ("dropped", drop::<UnlockedVault>),
    ] {
        // One copy of the vault key for each open vault, one of the file key for each open side of a file, and
        // nothing else. After every operation: the next one may overwrite what it left.
        let mut expect = |vaults: usize, files: usize, after: &str| {
            let found = memory.count(SECRETS);
            let expected = [4 * vaults, 4 * files, 0, 0, 0, 0, 0, 0, 0, 0];
            assert_eq!(found, expected, "{way}, after {after}");
        };
        let mut source = Known(0);
        let params = KdfParams::default();
        let native = Platform::Native;

        // Act, Assert
        let new = create_vault(PASSPHRASE, "Papers", params, &mut source).expect("a new vault");
        expect(1, 0, "create_vault");
        let next = rewrap_header(
            &new.vault,
            &new.header_bytes,
            PASSPHRASE,
            params,
            None,
            &mut Known(80),
        );
        let header = next.expect("a new header").header_bytes;
        expect(1, 0, "rewrap_header");
        let recovered = unlock_with_recovery(&header, &new.recovery_key, None, native);
        expect(2, 0, "unlock_with_recovery");
        close(recovered.expect("the recovery key opens it"));
        close(new.vault);
        expect(0, 0, "closing both");

        let vault = unlock(&header, PASSPHRASE, None, native).expect("the passphrase opens it");
        expect(1, 0, "unlock");
        source.0 = 168;
        let file_id = FileId::new(&mut source).expect("the known source never fails");
        let name = seal_name(&vault, "Papers.pdf", Some(&file_id), &mut Known(400));
        let name = name.expect("a short name");
        expect(1, 0, "seal_name");
        drop(open_name(&vault, &name, EntryKind::File).expect("its own name"));
        expect(1, 0, "open_name");
        let (mut encryptor, envelope) =
            begin_encrypt(&vault, &file_id, 5, 5, &mut source).expect("a small file");
        expect(1, 1, "begin_encrypt");
        let ciphertext = encryptor.next_chunk(b"hello").expect("the only chunk");
        expect(1, 1, "encrypting a chunk");
        let mut decryptor = begin_decrypt(&vault, &file_id, &envelope).expect("its own envelope");
        expect(1, 2, "begin_decrypt");
        decryptor
            .next_chunk(&ciphertext)
            .expect("an unchanged chunk");
        expect(1, 2, "decrypting a chunk");
        encryptor.finish().expect("a whole file");
        close(vault);
        expect(0, 1, "closing the vault and one side of the file");
        drop(decryptor);
        expect(0, 0, "closing everything");
    }
}
