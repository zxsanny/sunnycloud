//! ST-19-5: what a hostile server can send in place of an envelope and a content.

use super::*;
use crate::tests::{Errors, damaged};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// The same errors in the same order natively and in V8.
#[test]
fn none_of_ten_thousand_damaged_files_opens() {
    // Arrange: the envelope and the only chunk of a small file, one after the other.
    let mut source = seeded(60);
    let vault = vault(&mut source);
    let file_id = FileId::new(&mut source).expect("the seeded source never fails");
    let plaintext = content(300, 61);
    let Revision { envelope, chunks } =
        encrypt(&vault, &file_id, &plaintext, CHUNK_SIZE_MIN, &mut source);
    let genuine = [envelope.to_bytes().as_slice(), &chunks[0]].concat();
    let mut errors = Errors::new();

    for sent in damaged(&genuine, 62) {
        let (envelope, content) = sent.split_at(sent.len().min(ENVELOPE_LEN));

        // Act
        let outcome = FileEnvelope::from_bytes(envelope).and_then(|envelope| {
            let mut decryptor = begin_decrypt(&vault, &file_id, &envelope)?;
            let opened = decryptor.next_chunk(content)?;
            decryptor.finish().map(|()| opened)
        });

        // Assert
        errors.add(outcome.expect_err("a damaged file opened"));
    }
    assert_eq!(errors.digest(), "2f54654b87271843");
}
