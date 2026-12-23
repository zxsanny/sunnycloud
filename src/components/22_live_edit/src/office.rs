//! The server's side of the Office process (ADR-009, contract `office_process.md`). Every open file has an engine process of
//! its own there. One that dies or hangs takes its file's room with it and nothing else; the room comes back from its
//! journal.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use contracts::LiveEnd;
use office_shared::{answer, ask, head, read_head};
use sc_observability::log_warn;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::time::timeout;

use crate::content::NotWritten;

const OPEN_WAIT: Duration = Duration::from_secs(30);
const SAVE_WAIT: Duration = Duration::from_secs(60);
const CHECK_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, Error)]
pub(crate) enum OfficeError {
    #[error("the office process is not there")]
    NotThere(#[source] io::Error),
    /// It died, took too long or answered nonsense. The engine is not asked again.
    #[error("the office engine is gone")]
    Gone(#[source] io::Error),
    /// Not done, and nothing changed.
    #[error("the office engine refused: {0}")]
    Refused(String),
    #[error("not a file of this kind: {0}")]
    Unreadable(String),
}

#[derive(Debug, Error)]
enum WriteError {
    #[error("writing it: {0}")]
    Engine(#[source] OfficeError),
    #[error("checking it: {0}")]
    Check(#[source] OfficeError),
}

/// One engine process, for as long as this lives.
pub(crate) struct Engine {
    connection: Option<UnixStream>,
}

impl Engine {
    pub(crate) async fn start(office: &Path, name: &str) -> Result<Engine, OfficeError> {
        let connected = async {
            let mut connection = UnixStream::connect(office).await?;
            connection.write_all(format!("{name}\n").as_bytes()).await?;
            Ok(connection)
        };
        let connection = connected.await.map_err(OfficeError::NotThere)?;
        Ok(Engine {
            connection: Some(connection),
        })
    }

    /// One question with its payload in parts. An engine that has no answer within `wait` is ended.
    pub(crate) async fn ask(
        &mut self,
        question: u8,
        payload: &[&[u8]],
        wait: Duration,
    ) -> Result<Vec<u8>, OfficeError> {
        let gone = |kind: io::ErrorKind| OfficeError::Gone(kind.into());
        // Taken: an answer that never came must not be read as that of the next question.
        let mut connection = self
            .connection
            .take()
            .ok_or_else(|| gone(io::ErrorKind::NotConnected))?;
        let (kind, bytes) = timeout(wait, exchange(&mut connection, question, payload))
            .await
            .map_err(|_| gone(io::ErrorKind::TimedOut))?
            .map_err(OfficeError::Gone)?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let answered = match kind {
            answer::OK => Ok(bytes),
            answer::REFUSED => Err(OfficeError::Refused(text(&bytes))),
            answer::UNREADABLE => Err(OfficeError::Unreadable(text(&bytes))),
            _ => return Err(gone(io::ErrorKind::InvalidData)),
        };
        self.connection = Some(connection);
        answered
    }
}

async fn exchange(
    connection: &mut UnixStream,
    question: u8,
    payload: &[&[u8]],
) -> io::Result<(u8, Vec<u8>)> {
    let malformed = || io::Error::from(io::ErrorKind::InvalidData);
    let length = payload.iter().map(|part| part.len()).sum();
    let start = head(question, length).ok_or_else(malformed)?;
    connection.write_all(&start).await?;
    for part in payload {
        connection.write_all(part).await?;
    }
    let mut start = [0; 5];
    connection.read_exact(&mut start).await?;
    let (kind, length) = read_head(start).ok_or_else(malformed)?;
    let mut bytes = vec![0; length];
    connection.read_exact(&mut bytes).await?;
    Ok((kind, bytes))
}

/// An office file open in an engine, and the bytes it was opened from.
pub(crate) struct OfficeFile {
    office: PathBuf,
    pub(crate) engine: Engine,
    original: Vec<u8>,
}

impl OfficeFile {
    pub(crate) async fn open(
        office: &Path,
        engine: &str,
        original: Vec<u8>,
    ) -> Result<Self, LiveEnd> {
        let opened = async || {
            let mut started = Engine::start(office, engine).await?;
            started.ask(ask::OPEN, &[&original], OPEN_WAIT).await?;
            Ok(started)
        };
        let opened = match opened().await {
            // Once more: the Office process itself may have been started anew.
            Err(OfficeError::Gone(error)) => {
                log_warn!(
                    "an office engine ended while it opened a file",
                    err = &error
                );
                opened().await
            }
            opened => opened,
        };
        match opened {
            Ok(engine) => Ok(OfficeFile {
                office: office.to_owned(),
                engine,
                original,
            }),
            Err(error) => {
                log_warn!("an office file was not opened", err = &error);
                Err(match error {
                    OfficeError::NotThere(_) => LiveEnd::Failed,
                    // A file that ends its engine every time is as good as damaged.
                    OfficeError::Gone(_) | OfficeError::Refused(_) | OfficeError::Unreadable(_) => {
                        LiveEnd::Unreadable
                    }
                })
            }
        }
    }

    pub(crate) fn original(&self) -> &[u8] {
        &self.original
    }

    /// The engine has opened its saved file, so that is what the next save is compared with.
    pub(crate) fn went_on_from(&mut self, saved: Vec<u8>) {
        self.original = saved;
    }

    /// The file as it is now, once it is known to have everything of the original but what `gone` stands for (contract,
    /// "The check before a save").
    pub(crate) async fn save(&mut self, gone: &[u8]) -> Result<Vec<u8>, NotWritten> {
        match self.written(gone).await {
            Ok(file) => Ok(file),
            Err(error) => {
                log_warn!("an office file was not written", err = &error);
                Err(match error {
                    WriteError::Engine(OfficeError::Refused(_))
                    | WriteError::Check(OfficeError::Refused(_)) => NotWritten::Loss,
                    WriteError::Engine(_) => NotWritten::Broken,
                    WriteError::Check(_) => NotWritten::Unchecked,
                })
            }
        }
    }

    async fn written(&mut self, gone: &[u8]) -> Result<Vec<u8>, WriteError> {
        let file = self.engine.ask(ask::SAVE, &[], SAVE_WAIT).await;
        let file = file.map_err(WriteError::Engine)?;
        if file == self.original {
            return Ok(file);
        }
        let length = |part: &[u8]| (part.len() as u32).to_le_bytes();
        let payload: [&[u8]; 5] = [
            &length(gone),
            gone,
            &length(&self.original),
            &self.original,
            &file,
        ];
        let checked = async {
            let mut check = Engine::start(&self.office, office_shared::CHECK).await?;
            check.ask(ask::COMPARE, &payload, CHECK_WAIT).await
        };
        checked.await.map_err(WriteError::Check)?;
        Ok(file)
    }
}
