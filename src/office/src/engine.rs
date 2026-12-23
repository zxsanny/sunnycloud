//! What runs inside one engine process, and the talk with the server over its standard input and output.

use std::io::{self, Read, Write};

use office_shared::answer;

use crate::MEMORY;
use crate::check::Check;
use crate::excel::Excel;

/// One engine with at most one open file. It ends with its process.
pub trait Engine {
    fn answer(&mut self, question: u8, payload: &[u8]) -> Answer;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Done(Vec<u8>),
    /// Not done, and nothing changed.
    Refused(String),
    /// No file of this kind, or one above the limits.
    Unreadable(String),
}

/// How an engine is run. A program speaks the same frames over its standard input and output.
pub enum Kind {
    BuiltIn(fn() -> Box<dyn Engine>),
    Program {
        /// The program and its arguments.
        command: &'static [&'static str],
        /// The folders it reads. Nothing else is open to it. Bun needs `/proc/self` among them.
        reads: &'static [&'static str],
        /// All of its environment.
        env: &'static [(&'static str, &'static str)],
        /// Bytes of resident memory it may take.
        memory: u64,
    },
}

impl Kind {
    pub fn memory(&self) -> u64 {
        match self {
            Kind::BuiltIn(_) => MEMORY,
            Kind::Program { memory, .. } => *memory,
        }
    }
}

/// Where the image has Bun and the Word engine (`deploy/docker/api.Dockerfile`).
const BUN: &str = "/usr/local/bin/bun";
const WORD: &str = "/usr/local/lib/sunnycloud/word";

pub fn kind_of(name: &str) -> Option<Kind> {
    match name {
        office_shared::CHECK => Some(Kind::BuiltIn(|| Box::new(Check))),
        office_shared::EXCEL => Some(Kind::BuiltIn(|| Box::new(Excel::default()))),
        office_shared::WORD => Some(Kind::Program {
            command: &[
                BUN,
                "run",
                "--no-install",
                "/usr/local/lib/sunnycloud/word/main.js",
            ],
            reads: &[
                BUN,
                WORD,
                "/lib",
                "/lib64",
                "/usr/lib",
                "/proc/self",
                "/dev/null",
                "/dev/urandom",
            ],
            // Bun collects garbage only when it thinks memory is short; so it needs about half.
            env: &[("BUN_JSC_forceRAMSize", "300000000")],
            // The state, the file and the copies a save compares are all in there.
            memory: 2 * MEMORY,
        }),
        _ => None,
    }
}

/// Answers questions until the server hangs up.
pub fn talk(engine: &mut dyn Engine, mut from: impl Read, mut to: impl Write) -> io::Result<()> {
    let malformed = || io::Error::from(io::ErrorKind::InvalidData);
    let mut head = [0; 5];
    loop {
        match from.read_exact(&mut head) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        }
        let (question, length) = office_shared::read_head(head).ok_or_else(malformed)?;
        let mut payload = vec![0; length];
        from.read_exact(&mut payload)?;
        let (kind, bytes) = match engine.answer(question, &payload) {
            Answer::Done(bytes) => (answer::OK, bytes),
            Answer::Refused(why) => (answer::REFUSED, why.into_bytes()),
            Answer::Unreadable(why) => (answer::UNREADABLE, why.into_bytes()),
        };
        to.write_all(&office_shared::head(kind, bytes.len()).ok_or_else(malformed)?)?;
        to.write_all(&bytes)?;
        to.flush()?;
    }
}
