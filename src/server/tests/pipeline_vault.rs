//! AT-20-1, IT-20-3 and IT-20-6: two devices with the real `vault-core` share one vault on the real `sunnycloud serve`
//! binary of a `vault` build (PostgreSQL 18). What the server stores never shows a name, the content or a secret, and
//! what it changes is refused by the devices. The parts of the server alone are in `vault_http.rs`, `vault_report.rs`
//! and the suites of 02, 03, 06, 08 and 20; the erased account is in `20_vault_service/tests/vault/lifecycle.rs`.

#[cfg(feature = "vault")]
mod pipeline_support;
#[cfg(feature = "vault")]
mod root_support;
#[cfg(feature = "vault")]
mod serve_support;
#[cfg(feature = "vault")]
mod vault_phone;
#[cfg(feature = "vault")]
mod vault_support;

#[cfg(feature = "vault")]
mod v12 {
    use serde_json::{Value, json};
    use sqlx::Connection;
    use uuid::Uuid;
    use vault_core::{
        EntryKind, FileEnvelope, FileId, KdfParams, OsRandom, Platform, UnlockedVault, VaultError,
        begin_decrypt, begin_encrypt, create_vault, generate_passphrase, open_name, rewrap_header,
        seal_name, unlock,
    };

    use crate::pipeline_support::{File, Pipeline, content, uuid_of};
    use crate::serve_support::http::{Response, call};
    use crate::vault_support::{create_body, replace_body};

    const NAMES: [&str; 2] = ["Salary slip 2026.pdf", "Passport scan.jpg"];
    const MARKER: &[u8] = b"a line that only the owner may read";
    const LIMIT: u64 = 104_857_600;

    /// `method path` from the account's browser session: a device token may not change a vault.
    fn session(p: &Pipeline, method: &str, path: &str, tag: Option<&str>, body: &str) -> Response {
        let mut headers = vec![("Content-Type", "application/json".to_owned())];
        headers.extend(tag.map(|tag| ("If-Match", tag.to_owned())));
        let token = &p.account.token;
        call(
            p.stack.ports.public,
            method,
            path,
            token,
            &headers,
            body.as_bytes(),
        )
    }

    /// The header as a device reads it, and its `ETag`.
    fn read_header(p: &Pipeline, vault: Uuid) -> (Vec<u8>, String) {
        use base64::Engine;
        let read = session(p, "GET", &format!("/api/v1/vaults/{vault}"), None, "");
        assert_eq!(read.status, 200, "{read:?}");
        let header = read.json()["header"].as_str().expect("a header").to_owned();
        let header = base64::engine::general_purpose::STANDARD.decode(header);
        let tag = read.header("etag").expect("an ETag").to_owned();
        (header.expect("base64"), tag)
    }

    /// Encrypts `plaintext` on a device and uploads it; the node.
    fn upload(
        p: &Pipeline,
        vault: &UnlockedVault,
        folder: Uuid,
        name: &str,
        plaintext: &[u8],
    ) -> Uuid {
        let source = &mut OsRandom;
        let file_id = FileId::new(source).expect("random bytes");
        let name = seal_name(vault, name, Some(&file_id), source).expect("a short name");
        let (mut encryptor, envelope) =
            begin_encrypt(vault, &file_id, plaintext.len() as u64, LIMIT, source)
                .expect("a small file");
        let chunk = encryptor.chunk_size() as usize;
        let mut bytes = Vec::new();
        for part in plaintext.chunks(chunk) {
            bytes.extend(encryptor.next_chunk(part).expect("the next chunk"));
        }
        encryptor.finish().expect("the whole file");
        let file = File {
            key: Uuid::new_v4(),
            name,
            bytes,
        };
        assert_eq!(p.stage(&file).status, 200);
        let meta: Value = serde_json::from_str(&envelope.to_json()).expect("JSON");
        let entry = json!({
            "staged_key": file.key, "parent_id": folder, "name": file.name, "client_meta": meta,
        });
        let committed = p.commit_batch(Uuid::new_v4(), &[entry]);
        let result = &committed.json()["entries"][0];
        assert_eq!(result["status"], "committed", "{result}");
        uuid_of(result, "node_id")
    }

    /// What the server gives for a file: its id from the encrypted name, its envelope and its bytes.
    struct Served {
        name: String,
        file_id: FileId,
        envelope: FileEnvelope,
        bytes: Vec<u8>,
    }

    fn served(p: &Pipeline, vault: &UnlockedVault, listed: &Value) -> Served {
        let name = listed["name"].as_str().expect("a name");
        let opened = open_name(vault, name, EntryKind::File).expect("a name of this vault");
        let revision = uuid_of(listed, "current_revision");
        let revision = p.call("GET", &format!("/api/v1/revisions/{revision}"), &[], &[]);
        let node = uuid_of(listed, "node_id");
        let content = p.call("GET", &format!("/api/v1/nodes/{node}/content"), &[], &[]);
        assert_eq!((revision.status, content.status), (200, 200));
        let meta = revision.json()["client_meta"].to_string();
        Served {
            name: opened.name.to_string(),
            file_id: opened.file_id.expect("a file's name carries its id"),
            envelope: FileEnvelope::from_json(&meta).expect("the envelope that was committed"),
            bytes: content.body,
        }
    }

    fn decrypt(
        vault: &UnlockedVault,
        id: &FileId,
        of: &Served,
        bytes: &[u8],
    ) -> Result<Vec<u8>, VaultError> {
        let mut decryptor = begin_decrypt(vault, id, &of.envelope)?;
        let chunk = decryptor.chunk_size() as usize;
        let mut plaintext = Vec::new();
        for part in bytes.chunks(chunk) {
            plaintext.extend(decryptor.next_chunk(part)?);
        }
        decryptor.finish()?;
        Ok(plaintext)
    }

    async fn overwrite_header(p: &Pipeline, vault: Uuid, header: &[u8]) {
        let mut admin = p.stack.root.db.admin().await;
        sqlx::query("UPDATE vaults SET header = $1 WHERE id = $2")
            .bind(header)
            .bind(vault)
            .execute(&mut admin)
            .await
            .expect("write the old header back");
        admin.close().await.expect("close admin connection");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn two_devices_share_a_vault_and_the_server_can_neither_read_nor_change_it() {
        // Arrange: device A makes the vault and puts two files into it.
        let p = Pipeline::start(&[]).await;
        let source = &mut OsRandom;
        let native = Platform::Native;
        let passphrase = generate_passphrase(source).expect("random bytes");
        let a = create_vault(&passphrase, "Papers", KdfParams::default(), source)
            .expect("a generated passphrase");
        let folder = p.folder("Vault");
        let body = create_body(folder, &a.header_bytes);
        let created = session(&p, "POST", "/api/v1/vaults", None, &body);
        assert_eq!(created.status, 201, "{created:?}");
        let id = uuid_of(&created.json(), "id");
        // One file of two chunks and one that declares itself a JPEG by its first bytes.
        let originals = [
            [MARKER, &content(1, 1_200_000)].concat(),
            [&[0xFF, 0xD8, 0xFF, 0xE0][..], MARKER, &content(2, 5_000)].concat(),
        ];
        let mut nodes = Vec::new();
        for (name, plaintext) in NAMES.iter().zip(&originals) {
            nodes.push(upload(&p, &a.vault, folder, name, plaintext));
        }

        // Act: device B finds the vault, opens it and reads both files.
        let listed = session(&p, "GET", "/api/v1/vaults", None, "").json();
        let (first_header, first_tag) = read_header(&p, uuid_of(&listed["items"][0], "id"));
        let b = unlock(&first_header, &passphrase, None, native).expect("the same passphrase");
        let children = p.children(folder);
        let files: Vec<Served> = children.iter().map(|child| served(&p, &b, child)).collect();

        // Assert
        assert_eq!(b.name(), "Papers");
        for (name, original) in NAMES.iter().zip(&originals) {
            let file = files
                .iter()
                .find(|file| file.name == *name)
                .expect("the name");
            let read = decrypt(&b, &file.file_id, file, &file.bytes);
            assert!(read.as_ref() == Ok(original), "{name}");
            assert!(
                !file
                    .bytes
                    .windows(MARKER.len())
                    .any(|bytes| bytes == MARKER)
            );
        }
        // A server that swaps two files: the id in the name, then the first chunk.
        let [one, two] = &files[..] else {
            panic!("two files, not {}", files.len());
        };
        let other_envelope = decrypt(&b, &one.file_id, two, &two.bytes);
        assert_eq!(other_envelope, Err(VaultError::WrappedKeyRejected));
        let other_content = decrypt(&b, &one.file_id, one, &two.bytes);
        assert!(other_content.is_err(), "the content of another file");
        // No preview and no link of a file that the server cannot read.
        for node in nodes {
            let share = session(
                &p,
                "POST",
                "/api/v1/shares",
                None,
                &json!({"node_id": node}).to_string(),
            );
            assert_eq!(share.json()["code"], "target_not_shareable", "{share:?}");
        }
        let secrets = [NAMES[0], NAMES[1], "Papers", &passphrase, &a.recovery_key];
        for secret in secrets {
            assert_eq!(p.stack.rows_containing(secret).await, [""; 0], "{secret}");
        }
        let stored = children[0]["name"].as_str().expect("a name");
        assert_ne!(
            p.stack.rows_containing(stored).await,
            [""; 0],
            "the search works"
        );

        // Act: A changes the passphrase; B still holds the old ETag.
        let new_passphrase = generate_passphrase(source).expect("random bytes");
        let params = KdfParams::default();
        let next = rewrap_header(
            &a.vault,
            &first_header,
            &new_passphrase,
            params,
            None,
            source,
        )
        .expect("the newest header");
        let path = format!("/api/v1/vaults/{id}/header");
        let body = replace_body(&next.header_bytes);
        let replaced = session(&p, "PUT", &path, Some(&first_tag), &body);
        let late = session(&p, "PUT", &path, Some(&first_tag), &body);
        let (second_header, _) = read_header(&p, id);
        let old_passphrase = unlock(&second_header, &passphrase, Some(&b.known()), native);
        let b = unlock(&second_header, &new_passphrase, Some(&b.known()), native)
            .expect("a newer header of the known vault");

        // Assert
        assert_eq!((replaced.status, late.status), (200, 412));
        assert_eq!(second_header, next.header_bytes);
        assert_eq!(
            old_passphrase.err(),
            Some(VaultError::WrongPassphraseOrTampered)
        );

        // Act: a restored backup, or a hostile server, gives the first header again.
        overwrite_header(&p, id, &first_header).await;
        let (rolled_back, _) = read_header(&p, id);
        let returning = unlock(&rolled_back, &passphrase, Some(&b.known()), native);
        let never_seen = unlock(&rolled_back, &passphrase, None, native);

        // Assert: the device that knows better refuses; one that never saw the vault cannot know (19 section 3).
        assert_eq!(
            returning.err(),
            Some(VaultError::HeaderRolledBack { seen: 1, pinned: 2 })
        );
        assert!(never_seen.is_ok());
        p.finish().await;
    }
}
