//! ST-19-5: no envelope, content or encrypted name of a hostile server opens, crashes the client or takes much memory.
//! The first byte of the input picks the case; the rest is XORed over a genuine file or name, or sent as it is.
#![no_main]

use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use libfuzzer_sys::fuzz_target;
use vault_core::{
    EntryKind, FileEnvelope, FileId, KdfParams, RandomSource, UnlockedVault, VaultError,
    begin_decrypt, begin_encrypt, create_vault, open_name, seal_name,
};

const ENVELOPE_LEN: usize = 120;
const CONTENT: [u8; 300] = [7; 300];
const NAME: &str = "Звіт 2026.pdf";

struct Counted(u8);

impl RandomSource for Counted {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        for byte in dest {
            self.0 = self.0.wrapping_add(1);
            *byte = self.0;
        }
        Ok(())
    }
}

struct Genuine {
    vault: UnlockedVault,
    file_id: FileId,
    /// The envelope's bytes, then the only chunk.
    file: Vec<u8>,
    name: Vec<u8>,
}

static GENUINE: LazyLock<Genuine> = LazyLock::new(|| {
    let source = &mut Counted(0);
    let passphrase = "correct horse battery staple wagon";
    let vault = create_vault(passphrase, "", KdfParams::default(), source)
        .expect("a valid passphrase and name")
        .vault;
    let file_id = FileId::new(source).expect("this source never fails");
    let (mut encryptor, envelope) =
        begin_encrypt(&vault, &file_id, CONTENT.len() as u64, 1 << 20, source)
            .expect("a small file");
    let json = envelope.to_json();
    let text = json.split('"').nth(3).expect("the only value");
    let mut file = URL_SAFE_NO_PAD.decode(text).expect("base64url");
    assert_eq!(file.len(), ENVELOPE_LEN);
    file.extend(encryptor.next_chunk(&CONTENT).expect("the only chunk"));
    let name = seal_name(&vault, NAME, Some(&file_id), source).expect("a short name");
    let name = URL_SAFE_NO_PAD.decode(name).expect("base64url");
    Genuine {
        vault,
        file_id,
        file,
        name,
    }
});

fn damaged(genuine: &[u8], change: &[u8]) -> Vec<u8> {
    let genuine = genuine.iter().chain(std::iter::repeat(&0));
    change.iter().zip(genuine).map(|(a, b)| a ^ b).collect()
}

fn open_file(json: &str, content: &[u8]) -> Result<Vec<u8>, VaultError> {
    let Genuine { vault, file_id, .. } = &*GENUINE;
    let envelope = FileEnvelope::from_json(json)?;
    let mut decryptor = begin_decrypt(vault, file_id, &envelope)?;
    let opened = decryptor.next_chunk(content)?;
    decryptor.finish()?;
    Ok(opened)
}

fuzz_target!(|data: &[u8]| {
    let Some((case, change)) = data.split_first() else {
        return;
    };
    let vault = &GENUINE.vault;
    match case % 3 {
        0 => {
            let sent = damaged(&GENUINE.file, change);
            let (envelope, content) = sent.split_at(sent.len().min(ENVELOPE_LEN));
            let text = URL_SAFE_NO_PAD.encode(envelope);
            let opened = open_file(&format!(r#"{{"vault_envelope":"{text}"}}"#), content);
            assert_eq!(opened.is_ok(), sent == GENUINE.file);
        }
        1 => {
            let sent = damaged(&GENUINE.name, change);
            let listed = URL_SAFE_NO_PAD.encode(&sent);
            assert!(open_name(vault, &listed, EntryKind::Folder).is_err());
            let opened = open_name(vault, &listed, EntryKind::File);
            // What follows the name is the server's suffix, so only a change of the name itself is an error.
            assert_eq!(opened.is_ok(), sent.starts_with(&GENUINE.name));
        }
        _ => {
            let text = String::from_utf8_lossy(change);
            assert!(open_file(&text, change).is_err());
            assert!(open_name(vault, &text, EntryKind::File).is_err());
        }
    }
});
