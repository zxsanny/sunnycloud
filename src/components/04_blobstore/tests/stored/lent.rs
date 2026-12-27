//! Files that exist only on lent computers (AZ-4749): the same bytes come back whichever computer has them, a computer that
//! stops or lies is replaced within the same read, and no unverified byte is ever released.

use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use contracts::{
    BlobError, BlobReader as _, BlobRef, ByteRange, CopyCheck, LentReadError, LentReader,
    MAX_LENT_PIECE, MovedFiles as _, StoredBlobs as _, async_trait,
};
use sunnycloud_blobstore::{BlobVolumeSpace, FileBlobReader, FileStoredBlobs, MovedOutFiles};
use uuid::Uuid;

use crate::stored::kit::{main_server, new_reader, read_stored, rig_config};
use crate::stored::moved_system_scope_repo::mark;
use crate::stored::support::{Rig, consume, data};

const ONE: Uuid = Uuid::from_u128(1);
const TWO: Uuid = Uuid::from_u128(2);
const MIB: usize = 1 << 20;

#[derive(Clone, Copy, PartialEq)]
enum Computer {
    Good,
    /// Answers this many reads, then none.
    StopsAfter(usize),
    /// Connected, but without the file.
    Empty,
    /// Every byte from this one on is changed.
    WrongFrom(u64),
}

/// The computers, asked in the order of their ids.
#[derive(Default)]
struct Computers {
    connected: Mutex<HashMap<Uuid, Computer>>,
    file: Mutex<Vec<u8>>,
    reads: Mutex<Vec<(Uuid, u64, u32)>>,
    wrong: Mutex<Vec<Uuid>>,
}

impl Computers {
    fn set(&self, computers: &[(Uuid, Computer)]) {
        *self.connected.lock().expect("a lock") = computers.iter().copied().collect();
        self.reads.lock().expect("a lock").clear();
        self.wrong.lock().expect("a lock").clear();
    }

    fn wrong(&self) -> Vec<Uuid> {
        self.wrong.lock().expect("a lock").clone()
    }
}

#[async_trait]
impl LentReader for Computers {
    fn connected(&self) -> Vec<Uuid> {
        let connected = self.connected.lock().expect("a lock");
        connected.keys().copied().collect()
    }

    async fn holders(&self, _: Uuid) -> Result<Vec<Uuid>, LentReadError> {
        let mut ids: Vec<Uuid> = self
            .connected
            .lock()
            .expect("a lock")
            .keys()
            .copied()
            .collect();
        ids.sort();
        Ok(ids)
    }

    async fn read(
        &self,
        machine_id: Uuid,
        _: Uuid,
        offset: u64,
        len: u32,
    ) -> Result<Bytes, LentReadError> {
        assert!(len <= MAX_LENT_PIECE, "asked for {len}");
        let mut connected = self.connected.lock().expect("a lock");
        let computer = connected
            .get_mut(&machine_id)
            .ok_or(LentReadError::Unreachable)?;
        self.reads
            .lock()
            .expect("a lock")
            .push((machine_id, offset, len));
        let start = offset as usize;
        let mut bytes = self.file.lock().expect("a lock")[start..start + len as usize].to_vec();
        match computer {
            Computer::Good => {}
            Computer::Empty => return Err(LentReadError::NotHeld),
            Computer::StopsAfter(0) => {
                connected.remove(&machine_id);
                return Err(LentReadError::Unreachable);
            }
            Computer::StopsAfter(left) => *left -= 1,
            Computer::WrongFrom(at) => {
                for (index, byte) in bytes.iter_mut().enumerate() {
                    if offset + index as u64 >= *at {
                        *byte ^= 1;
                    }
                }
            }
        }
        Ok(bytes.into())
    }

    async fn wrong_copy(&self, machine_id: Uuid, _: Uuid) -> Result<(), LentReadError> {
        self.wrong.lock().expect("a lock").push(machine_id);
        Ok(())
    }
}

struct Away {
    rig: Rig,
    computers: Arc<Computers>,
    reader: FileBlobReader,
    stored: FileStoredBlobs,
    moved: MovedOutFiles,
    blob: BlobRef,
    plain: Arc<Vec<u8>>,
    sealed: Vec<u8>,
}

impl Away {
    /// A file of `len` bytes that moved out.
    async fn new(len: usize) -> Away {
        let rig = Rig::new().await;
        let computers = Arc::new(Computers::default());
        let stored = main_server(&rig).with_lent(computers.clone());
        let space = Arc::new(BlobVolumeSpace::new(&rig_config(&rig)));
        let moved = stored.moved_files(rig.api.clone(), space);
        let plain = data(1, len);
        let blob = rig.store(&plain).await;
        let sealed = fs::read(rig.path(blob.blob_id)).expect("stored file");
        assert!(mark(&rig, &moved, blob.blob_id).await);
        moved.drop_file(blob.blob_id).await.expect("dropped");
        *computers.file.lock().expect("a lock") = sealed.clone();
        let reader = new_reader(&rig).with_lent(computers.clone());
        Away {
            rig,
            computers,
            reader,
            stored,
            moved,
            blob,
            plain,
            sealed,
        }
    }

    /// The bytes that came and whether the stream failed.
    async fn read(&self, range: Option<ByteRange>) -> Result<(Vec<u8>, bool), BlobError> {
        let BlobRef {
            blob_id,
            size,
            wrapped_key,
            master_key_id,
        } = &self.blob;
        let stream = self
            .reader
            .open(*blob_id, wrapped_key, *master_key_id, *size, range)
            .await?;
        let consumed = consume(stream).await;
        Ok((consumed.bytes, consumed.error.is_some()))
    }

    async fn marked_lost(&self) -> i64 {
        self.rig
            .db
            .admin_count("SELECT count(*) FROM blobs WHERE unavailable_at IS NOT NULL")
            .await
    }

    async fn finish(self) {
        let Away {
            rig,
            reader,
            stored,
            moved,
            ..
        } = self;
        drop((reader, stored, moved));
        rig.finish().await;
    }
}

fn range(start: usize, end: usize) -> Option<ByteRange> {
    Some(ByteRange {
        start: start as u64,
        end: end as u64,
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn whole_reads_and_ranges_give_the_bytes_the_file_had() {
    // Arrange
    let len = 20 * MIB + 12_345;
    let away = Away::new(len).await;
    away.computers.set(&[(ONE, Computer::Good)]);
    let ranges = [
        (0, 0),
        (0, len - 1),
        (65_535, 65_536),
        (7 * MIB + 5, 7 * MIB + 90_000),
        (len - 1, len - 1),
    ];

    // Act
    let whole = away.read(None).await.expect("opened");
    let pieces = away.computers.reads.lock().expect("a lock").len();
    let mut parts = Vec::new();
    for (start, end) in ranges {
        parts.push(away.read(range(start, end)).await.expect("opened"));
    }
    let past = away.read(range(len, len)).await;

    // Assert
    assert!(whole == (away.plain.to_vec(), false));
    assert!(pieces <= 9, "{pieces} reads for 20 MiB");
    for ((start, end), part) in ranges.into_iter().zip(parts) {
        assert!(
            part == (away.plain[start..=end].to_vec(), false),
            "{start}-{end}"
        );
    }
    assert!(matches!(past, Err(BlobError::RangeNotSatisfiable)));
    assert!(away.computers.wrong().is_empty());
    away.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_that_stops_or_lies_is_replaced_within_the_read() {
    // Arrange
    let away = Away::new(12 * MIB).await;
    let first = [
        (Computer::StopsAfter(0), false),
        (Computer::StopsAfter(3), false),
        (Computer::Empty, false),
        (Computer::WrongFrom(0), true),
        (Computer::WrongFrom(70), true),
        (Computer::WrongFrom(6_000_000), true),
        (Computer::WrongFrom(12 * MIB as u64), true),
    ];

    // Act
    let mut reads = Vec::new();
    for (computer, lies) in first {
        away.computers
            .set(&[(ONE, computer), (TWO, Computer::Good)]);
        reads.push((away.read(None).await, away.computers.wrong(), lies));
    }

    // Assert
    for (index, (read, wrong, lies)) in reads.into_iter().enumerate() {
        assert!(
            read.expect("opened") == (away.plain.to_vec(), false),
            "{index}"
        );
        assert_eq!(wrong, if lies { vec![ONE] } else { vec![] }, "{index}");
    }
    assert_eq!(away.marked_lost().await, 0);
    away.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn with_nobody_to_ask_the_file_is_offline_and_never_lost_and_no_wrong_byte_leaves() {
    // Arrange
    let away = Away::new(5 * MIB).await;

    // Act
    away.computers.set(&[]);
    let nobody = away.read(None).await;
    away.computers.set(&[
        (ONE, Computer::WrongFrom(0)),
        (TWO, Computer::StopsAfter(1)),
    ]);
    let nobody_right = away.read(None).await;
    away.computers
        .set(&[(ONE, Computer::WrongFrom(3 * MIB as u64))]);
    let (bytes, failed) = away.read(None).await.expect("opened");
    away.computers.set(&[(ONE, Computer::Good)]);
    let again = away.read(None).await.expect("opened");

    // Assert
    assert!(matches!(nobody, Err(BlobError::HoldersOffline)));
    assert!(matches!(nobody_right, Err(BlobError::HoldersOffline)));
    assert!(failed, "a cut read never looks whole");
    assert!(bytes.len() > 2 * MIB && away.plain.starts_with(&bytes));
    assert!(again == (away.plain.to_vec(), false));
    assert_eq!(away.marked_lost().await, 0);
    away.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_data_server_gets_the_stored_form_and_never_a_wrong_chunk() {
    // Arrange
    let away = Away::new(3 * MIB).await;
    let id = away.blob.blob_id;
    let last = away.sealed.len() - 1;
    let ranges = [(0, 10), (60, 70), (65_500, 200_000), (last, last)];

    // Act
    let len = away.stored.stored_len(id).await.expect("a length");
    away.computers
        .set(&[(ONE, Computer::WrongFrom(1_000_000)), (TWO, Computer::Good)]);
    let whole = read_stored(&away.stored, id, None).await.expect("opened");
    let mut parts = Vec::new();
    for (start, end) in ranges {
        let part = read_stored(&away.stored, id, range(start, end)).await;
        parts.push(part.expect("opened"));
    }
    let past = read_stored(&away.stored, id, range(0, last + 1)).await;

    // Assert
    assert_eq!(len, away.sealed.len() as u64);
    assert!(whole == away.sealed);
    for ((start, end), part) in ranges.into_iter().zip(parts) {
        assert!(part == away.sealed[start..=end], "{start}-{end}");
    }
    assert!(matches!(past, Err(BlobError::RangeNotSatisfiable)));
    away.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_of_one_computer_tells_right_wrong_and_absent_apart() {
    // Arrange: one chunk, so that every random choice meets the change.
    let away = Away::new(1000).await;
    let id = away.blob.blob_id;

    // Act
    let mut checks = Vec::new();
    for computers in [
        vec![(ONE, Computer::Good), (TWO, Computer::WrongFrom(0))],
        vec![(ONE, Computer::WrongFrom(500)), (TWO, Computer::Good)],
        vec![(ONE, Computer::Empty), (TWO, Computer::Good)],
        vec![(TWO, Computer::Good)],
    ] {
        away.computers.set(&computers);
        let check = away.moved.check_copy(id, ONE).await.expect("checked");
        checks.push((check, away.computers.wrong()));
    }

    // Assert
    assert_eq!(
        checks,
        [
            (CopyCheck::Right, vec![]),
            (CopyCheck::Wrong, vec![ONE]),
            (CopyCheck::Wrong, vec![ONE]),
            (CopyCheck::Unreachable, vec![]),
        ]
    );
    away.finish().await;
}
