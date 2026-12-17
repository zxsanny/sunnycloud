//! The content of files, one chunk at a time: from the phone's file into an encrypted working file, and from an encrypted
//! working file into the file the person chose. The second way begins only when the whole file has been checked, so a file
//! that was changed on the server leaves nothing behind, not even its good first part.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use sync_core::{DownloadSink, FileSource, ProgressSink};
use tracing::warn;
use vault_core::{FileId, FileStream, OsRandom, Session};

use crate::error::{PhoneVaultError, of_decryption, of_encryption, of_storage};
use crate::scratch::{Scratch, ScratchFile};

/// Stops the work on its thread when the call that waits for it is dropped: the person cancelled it.
pub(crate) struct Ended(Arc<AtomicBool>);

impl Ended {
    pub(crate) fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub(crate) fn flag(&self) -> Flag {
        Flag(Arc::clone(&self.0))
    }
}

impl Drop for Ended {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

pub(crate) struct Flag(Arc<AtomicBool>);

impl Flag {
    /// Nobody reads the answer of a call that has ended.
    fn check(&self) -> Result<(), PhoneVaultError> {
        if self.0.load(Ordering::Acquire) {
            return Err(PhoneVaultError::Failed);
        }
        Ok(())
    }
}

/// The progress of one half of the work: the encryption and the sending, or the fetching and the saving, count alike.
pub(crate) struct Half {
    sink: Arc<dyn ProgressSink>,
    second: bool,
}

impl Half {
    pub(crate) fn first(sink: &Arc<dyn ProgressSink>) -> Arc<Self> {
        Arc::new(Self {
            sink: Arc::clone(sink),
            second: false,
        })
    }

    pub(crate) fn second(sink: &Arc<dyn ProgressSink>) -> Arc<Self> {
        Arc::new(Self {
            sink: Arc::clone(sink),
            second: true,
        })
    }
}

impl ProgressSink for Half {
    fn on_progress(&self, done: u64, total: u64) {
        let before = if self.second { total } else { 0 };
        self.sink.on_progress(before + done, total * 2);
    }
}

pub(crate) struct Encrypted {
    pub(crate) file: ScratchFile,
    /// What goes into the revision's `client_meta`.
    pub(crate) envelope: String,
}

pub(crate) fn encrypt(
    session: &Session,
    file_id: &FileId,
    content: &dyn FileSource,
    max_file_bytes: u64,
    scratch: &Scratch,
    progress: &dyn ProgressSink,
    ended: &Flag,
) -> Result<Encrypted, PhoneVaultError> {
    let len = content.len().map_err(unreadable)?;
    let stream = session
        .begin_encrypt(file_id, len, max_file_bytes, &mut OsRandom)
        .map_err(of_encryption)?;
    let file = scratch.file().map_err(|error| of_storage(&error))?;
    let (mut read, mut written) = (0, 0);
    loop {
        ended.check()?;
        let wanted = u64::from(stream.chunk_size()).min(len - read);
        let chunk = read_chunk(content, read, wanted)?;
        read += wanted;
        let sealed = stream.next_chunk(chunk).map_err(of_encryption)?;
        file.write_at(&sealed, written)
            .map_err(|error| of_storage(&error))?;
        written += sealed.len() as u64;
        progress.on_progress(read, len);
        // An empty file has one chunk too.
        if read == len {
            break;
        }
    }
    stream.finish().map_err(of_encryption)?;
    if content.len().map_err(unreadable)? != len {
        return Err(PhoneVaultError::FileUnreadable);
    }
    Ok(Encrypted {
        file,
        envelope: stream.envelope(),
    })
}

/// A host may answer with less than was asked for; only an answer of nothing is the end of the file.
fn read_chunk(content: &dyn FileSource, offset: u64, len: u64) -> Result<Vec<u8>, PhoneVaultError> {
    let mut chunk = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
    while (chunk.len() as u64) < len {
        let missing = u32::try_from(len - chunk.len() as u64).unwrap_or(u32::MAX);
        let part = content
            .read_at(offset + chunk.len() as u64, missing)
            .map_err(unreadable)?;
        if part.is_empty() || part.len() as u64 > u64::from(missing) {
            return Err(PhoneVaultError::FileUnreadable);
        }
        chunk.extend_from_slice(&part);
    }
    Ok(chunk)
}

/// The host's error may name the file, so only its kind is logged.
fn unreadable(error: std::io::Error) -> PhoneVaultError {
    warn!(kind = ?error.kind(), "a file for the vault could not be read");
    PhoneVaultError::FileUnreadable
}

/// The host's file. It hears exactly once how it ended, also when the call is cancelled, so it can remove what it began.
pub(crate) struct Target {
    sink: Arc<dyn DownloadSink>,
    open: bool,
}

impl Target {
    pub(crate) fn new(sink: Arc<dyn DownloadSink>) -> Self {
        Self { sink, open: true }
    }

    fn write(&self, offset: u64, bytes: Vec<u8>) -> Result<(), PhoneVaultError> {
        let written = self.sink.write_verified(offset, Bytes::from(bytes));
        written.map_err(unwritable)
    }

    fn complete(mut self) -> Result<(), PhoneVaultError> {
        self.open = false;
        self.sink.finish(true).map_err(unwritable)
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        if self.open
            && let Err(error) = self.sink.finish(false)
        {
            warn!(kind = ?error.kind(), "the host could not remove an unfinished file");
        }
    }
}

fn unwritable(error: std::io::Error) -> PhoneVaultError {
    warn!(kind = ?error.kind(), "a file of the vault could not be saved");
    match error.kind() {
        std::io::ErrorKind::StorageFull => PhoneVaultError::PhoneFull,
        _ => PhoneVaultError::SaveFailed,
    }
}

/// Decrypts `file` twice: once to check all of it, then into `target`.
pub(crate) fn decrypt(
    session: &Session,
    file_id: &FileId,
    envelope: &str,
    file: &ScratchFile,
    target: Target,
    progress: &dyn ProgressSink,
    ended: &Flag,
) -> Result<(), PhoneVaultError> {
    let begin = || session.begin_decrypt(file_id, envelope.to_owned());
    let len = file.len().map_err(|error| of_storage(&error))?;
    each_chunk(
        &begin().map_err(of_decryption)?,
        file,
        len,
        ended,
        |_, _| Ok(()),
    )?;
    let mut written = 0;
    each_chunk(
        &begin().map_err(of_decryption)?,
        file,
        len,
        ended,
        |readable, read| {
            let next = written + readable.len() as u64;
            target.write(written, readable)?;
            written = next;
            progress.on_progress(read, len);
            Ok(())
        },
    )?;
    target.complete()
}

fn each_chunk(
    stream: &FileStream,
    file: &ScratchFile,
    len: u64,
    ended: &Flag,
    mut take: impl FnMut(Vec<u8>, u64) -> Result<(), PhoneVaultError>,
) -> Result<(), PhoneVaultError> {
    let mut read = 0;
    while read < len {
        ended.check()?;
        let sealed = file
            .read(read, stream.chunk_size() as usize)
            .map_err(|error| of_storage(&error))?;
        if sealed.is_empty() {
            break;
        }
        read += sealed.len() as u64;
        take(stream.next_chunk(sealed).map_err(of_decryption)?, read)?;
    }
    stream.finish().map_err(of_decryption)
}
