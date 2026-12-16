//! One vault and its open files behind the handles that the browser and the phone hold.

use super::*;
use crate::tests::{Seeded, seeded, vault};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const LIMIT: u64 = 1 << 30;

fn file_id(source: &mut Seeded) -> FileId {
    FileId::new(source).expect("the seeded source never fails")
}

/// Passes `input` through `stream` in chunks; `finish` is called in every case.
fn pass(stream: &FileStream, input: &[u8]) -> Result<Vec<u8>, VaultError> {
    let size = stream.chunk_size() as usize;
    let mut output = Vec::new();
    for chunk in input.chunks(size).chain(input.is_empty().then_some(input)) {
        output.extend(stream.next_chunk(chunk.to_vec())?);
    }
    stream.finish()?;
    Ok(output)
}

#[test]
fn two_files_open_at_once_do_not_mix() {
    // Arrange
    let mut source = seeded(40);
    let session = Session::new(vault(&mut source));
    let ids = [file_id(&mut source), file_id(&mut source)];
    let contents = [alloc::vec![1u8; (1 << 20) + 1], alloc::vec![2u8; 2 << 20]];
    let mut begin = |place: usize| {
        let length = contents[place].len() as u64;
        session
            .begin_encrypt(&ids[place], length, LIMIT, &mut source)
            .expect("within the limit")
    };
    let streams = [begin(0), begin(1)];
    let mut sealed = [Vec::new(), Vec::new()];

    // Act: chunk by chunk, one after the other.
    for chunk in 0..2 {
        for place in 0..2 {
            let part = contents[place]
                .chunks(1 << 20)
                .nth(chunk)
                .expect("2 chunks");
            let chunk = streams[place].next_chunk(part.to_vec());
            sealed[place].extend(chunk.expect("the next chunk"));
        }
    }

    // Assert
    for place in 0..2 {
        assert_eq!(streams[place].finish(), Ok(()));
        let stream = session
            .begin_decrypt(&ids[place], streams[place].envelope())
            .expect("its own envelope");
        assert_eq!(pass(&stream, &sealed[place]).as_ref(), Ok(&contents[place]));
        assert_eq!(
            streams[place].next_chunk(Vec::new()),
            Err(VaultError::Closed)
        );
        assert_eq!(streams[place].finish(), Err(VaultError::Closed));
    }
}

#[test]
fn locking_closes_every_handle_of_the_vault_and_of_its_files() {
    // Arrange
    let mut source = seeded(41);
    let session = Session::new(vault(&mut source));
    let id = file_id(&mut source);
    let encrypting = session
        .begin_encrypt(&id, 5, LIMIT, &mut source)
        .expect("within the limit");
    let decrypting = session
        .begin_decrypt(&id, encrypting.envelope())
        .expect("its own envelope");
    let copy = session.clone();

    // Act
    session.lock();
    session.lock();

    // Assert
    let closed = Some(VaultError::Closed);
    for handle in [&session, &copy] {
        assert_eq!(handle.with(|_| Ok(())).err(), closed);
        let begun = handle.begin_encrypt(&id, 5, LIMIT, &mut source);
        assert_eq!(begun.err(), closed);
    }
    for stream in [encrypting, decrypting] {
        assert_eq!(stream.next_chunk(alloc::vec![0; 5]).err(), closed);
        assert_eq!(stream.finish().err(), closed);
    }
}

#[test]
fn an_abandoned_file_gives_up_its_key() {
    // Arrange
    let mut source = seeded(42);
    let session = Session::new(vault(&mut source));
    let id = file_id(&mut source);
    let open_files = || guard(&session.0).as_ref().map(|open| open.streams.len());
    let stream = session.begin_encrypt(&id, 5, LIMIT, &mut source);
    let before = open_files();

    // Act
    drop(stream);

    // Assert
    assert_eq!((before, open_files()), (Some(1), Some(0)));
}
