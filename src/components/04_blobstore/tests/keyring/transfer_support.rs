//! A main server and data servers for the ring transfer tests: real key files, real volume folders, real key pairs.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use contracts::{RECIPIENT_PUBLIC_KEY_LEN, RecipientSecret, SealContext};
use sc_audit::AuditWriter;
use sc_testdb::clock_at_start;
use sunnycloud_blobstore::MasterKeyring;
use uuid::Uuid;

use crate::keyring::support::Env;

pub const KEY_THREE: [u8; 32] = [0x33; 32];

/// The bundle version the transfer tests seal with, unless a test is about the version.
pub const VERSION: i64 = 7;

/// A main server on its own volume folder `name`, with key `i + 1` read from `keys[i]`, loaded and verified.
pub async fn main_server(
    env: &Env,
    name: &str,
    keys: &[&[u8; 32]],
    current: Option<u64>,
) -> MasterKeyring {
    let volume = env.scratch.0.join(name).join("volume");
    fs::create_dir_all(&volume).expect("main volume");
    let mut ring = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        let path = env
            .scratch
            .key_file(&format!("{name}-k{}.key", index + 1), *key);
        ring.push(format!("{}={}", index + 1, path.display()));
    }
    let first = env.scratch.0.join(format!("{name}-k1.key"));
    let mut config = env.config(&first, Some(&ring.join(",")), current);
    config.blob_root = Some(volume.to_string_lossy().into_owned());
    let keyring = env.keyring(config);
    keyring.load_and_verify().await.expect("main server start");
    keyring
}

pub struct DataServer {
    pub id: Uuid,
    pub volume: PathBuf,
    pub folder: PathBuf,
    pub secret: RecipientSecret,
    pub public: [u8; RECIPIENT_PUBLIC_KEY_LEN],
}

impl DataServer {
    /// An empty volume folder, a key folder that does not exist yet and a key pair made by the port.
    pub fn new(env: &Env, name: &str) -> Self {
        let volume = env.scratch.0.join(name).join("volume");
        fs::create_dir_all(&volume).expect("data server volume");
        let folder = env.scratch.0.join(name).join("keys");
        let (secret, public) = folder_keyring(env, &volume, &folder)
            .new_recipient()
            .expect("key pair");
        DataServer {
            id: Uuid::new_v4(),
            volume,
            folder,
            secret,
            public,
        }
    }

    /// A fresh process of this data server: its ring is what its key folder and key check hold.
    pub fn keyring(&self, env: &Env) -> MasterKeyring {
        folder_keyring(env, &self.volume, &self.folder)
    }

    /// This data server's id with [`VERSION`].
    pub fn context(&self) -> SealContext {
        SealContext {
            data_server_id: self.id,
            version: VERSION,
        }
    }

    pub fn key_check(&self) -> PathBuf {
        self.volume.join(".keycheck")
    }

    /// Every file of the key folder and the key check, by name: bytes and inode.
    pub fn files(&self) -> BTreeMap<String, (Vec<u8>, u64)> {
        let mut files = BTreeMap::new();
        let mut paths = vec![self.key_check()];
        if self.folder.exists() {
            let entries = fs::read_dir(&self.folder).expect("key folder");
            paths.extend(entries.map(|entry| entry.expect("key folder entry").path()));
        }
        for path in paths.into_iter().filter(|path| path.exists()) {
            let name = path
                .file_name()
                .expect("name")
                .to_string_lossy()
                .into_owned();
            let inode = fs::metadata(&path).expect("metadata").ino();
            files.insert(name, (fs::read(&path).expect("read"), inode));
        }
        files
    }
}

fn folder_keyring(env: &Env, volume: &Path, folder: &Path) -> MasterKeyring {
    let unused = env.scratch.0.join("not-read.key");
    let mut config = env.config(&unused, None, None);
    config.blob_root = Some(volume.to_string_lossy().into_owned());
    let audit = AuditWriter::new(env.api.clone(), clock_at_start());
    MasterKeyring::with_key_folder(config, folder.to_path_buf(), env.api.clone(), audit)
}
