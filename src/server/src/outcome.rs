use serde_json::{Map, Value};

use crate::exit::Exit;
use crate::secret::OneTimeSecret;

/// How a command that ran to the end went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Success,
    Warnings,
    /// The command ran and found problems (`scrub run` mismatch, `doctor` Fail).
    Findings,
    /// A SIGINT ended the command in order (`serve` after its shutdown, `scrub run` after its closing call).
    Interrupted,
}

impl Class {
    pub(crate) const fn exit(self) -> Exit {
        match self {
            Class::Success => Exit::Success,
            Class::Warnings => Exit::Warnings,
            Class::Findings => Exit::Failed,
            Class::Interrupted => Exit::Interrupted,
        }
    }

    /// Value of `result` (and of `code`) in the `--json` envelope.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Class::Success => "ok",
            Class::Warnings => "warnings",
            Class::Findings => "findings",
            Class::Interrupted => "interrupted",
        }
    }
}

/// What a command hands to the writer: its class, the facts, and at most one one-time secret.
#[derive(Debug)]
pub struct Outcome {
    pub(crate) class: Class,
    pub(crate) data: Map<String, Value>,
    pub(crate) secret: Option<OneTimeSecret>,
    pub(crate) document: Option<String>,
}

impl Outcome {
    pub fn new(class: Class) -> Self {
        Self {
            class,
            data: Map::new(),
            secret: None,
            document: None,
        }
    }

    pub fn success() -> Self {
        Self::new(Class::Success)
    }

    pub fn field(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.data.insert(key.to_owned(), value.into());
        self
    }

    /// Exit 1 with a word about it when the work was done but the activity log has no entry of it.
    pub(crate) fn recorded(mut self, recorded: bool) -> Self {
        if recorded {
            return self;
        }
        if self.class == Class::Success {
            self.class = Class::Warnings;
        }
        self.field(
            "activity_log",
            "no entry: writing it failed, see the server log",
        )
    }

    /// A document that is the whole of stdout, byte for byte, in text and in `--json` mode (`openapi`): it is
    /// already one JSON object and must stay equal to what the server serves, so no envelope wraps it.
    pub fn document(mut self, document: &str) -> Self {
        self.document = Some(document.to_owned());
        self
    }

    pub fn with_secret(mut self, secret: OneTimeSecret) -> Self {
        self.secret = Some(secret);
        self
    }

    pub fn exit(&self) -> Exit {
        self.class.exit()
    }
}
