//! `FolderImport` (AZ-4718, contract `folder_import.md`): the operator's import of a folder on the server into one
//! person's files. The caller walks the folder and hands its entries over; 03 plans them against the person's tree
//! and writes every file through its own upload and commit, so the tree keeps one writer.

use async_trait::async_trait;
use sc_clock::Timestamp;
use thiserror::Error;
use uuid::Uuid;

use crate::blob::ByteStream;
use crate::common::Fault;

/// A path below the source folder, one name per level, as the source spells it.
pub type SourcePath = Vec<String>;

/// One entry of the source walk. A folder comes before everything under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEntry {
    pub path: SourcePath,
    pub kind: SourceKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceKind {
    File {
        size: u64,
        mtime: Timestamp,
    },
    Folder,
    /// A symbolic link: never followed.
    Link,
    /// The walk could not read it; `reason` is shown to the operator.
    Unreadable {
        reason: String,
    },
}

/// Why an entry was not imported. The run goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    Link,
    Unreadable(String),
    /// The name is one the tree refuses; the text says why.
    RefusedName(String),
    /// Another entry of the same folder has the same name for the tree (names are compared as the tree does).
    SameNameAs(String),
    /// A file of this name is where the folder would go.
    FileInTheWay,
    /// A folder of this name is where the file would go.
    FolderInTheWay,
    /// The place is in a vault, whose content only the person's devices can encrypt.
    InVault,
    /// A folder above it was skipped.
    UnderSkippedFolder,
    /// The file changed or failed while it was read; a later run tries it again.
    ChangedWhileReading,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub path: SourcePath,
    pub reason: SkipReason,
}

/// The file already in the person's tree that a changed source file becomes a new revision of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExistingFile {
    pub node_id: Uuid,
    pub revision_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    pub path: SourcePath,
    pub size: u64,
    pub mtime: Timestamp,
    pub existing: Option<ExistingFile>,
}

/// What a run will do. Nothing is written while it is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPlan {
    /// The target folder below the person's root, one name per level; empty is the root.
    pub target: Vec<String>,
    /// Folders to create below the target, each after its parent.
    pub folders: Vec<SourcePath>,
    pub files: Vec<PlannedFile>,
    /// Files already there with the same size and modification time (to the second).
    pub already_there: u64,
    pub skipped: Vec<Skipped>,
    /// The bytes of `files`.
    pub new_bytes: u64,
}

/// A planned file whose folder exists: ready for [`FolderImport::import_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyFile {
    pub path: SourcePath,
    pub parent_id: Uuid,
    pub size: u64,
    pub mtime: Timestamp,
    pub existing: Option<ExistingFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOutcome {
    /// A new file, or a new revision of the existing one.
    Imported,
    /// Someone changed the file during the run: the import is kept as a conflict copy beside it.
    ConflictCopy,
    Skipped(SkipReason),
}

/// Refusals that stop the run.
#[derive(Debug, Error)]
pub enum ImportError {
    #[error("no such account")]
    AccountNotFound,
    #[error("the account is not active")]
    AccountNotActive,
    #[error("the target `{0}` is not a valid path: {1}")]
    TargetInvalid(String, String),
    #[error("the target `{0}` is a file")]
    TargetNotAFolder(String),
    #[error("the target `{0}` is in a vault; only the person's devices can encrypt its content")]
    TargetInVault(String),
    #[error("the import needs {needed} bytes and {free} bytes are free")]
    NoSpace { needed: u64, free: u64 },
    #[error("the person's space is full")]
    QuotaExceeded,
    #[error("the storage is full")]
    StorageFull,
    /// The person's open uploads are at their limit (their devices share it), or the server is overloaded.
    #[error("the server or the person's uploads are busy; run the import again")]
    Busy,
    #[error("the person's tree changed during the run at `{0}`; run the import again")]
    TreeChanged(String),
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

#[async_trait]
pub trait FolderImport: Send + Sync {
    /// Reads the person's tree under `target` (a `/`-separated path below the root, empty for the root) and plans
    /// `entries`; refuses a target in a vault or a file, and a run whose new bytes exceed the free space.
    async fn plan(
        &self,
        account: Uuid,
        target: &str,
        entries: &[SourceEntry],
    ) -> Result<ImportPlan, ImportError>;

    /// Creates the target and the planned folders that are missing; returns the files with their folder ids.
    async fn prepare(
        &self,
        account: Uuid,
        plan: &ImportPlan,
    ) -> Result<Vec<ReadyFile>, ImportError>;

    /// Uploads `body` (the whole file) and commits it as a revision made by the device "import", with the source
    /// modification time. `progress` gets the bytes of each block read. A source that fails or differs in size
    /// is skipped as [`SkipReason::ChangedWhileReading`].
    async fn import_file(
        &self,
        account: Uuid,
        file: &ReadyFile,
        body: ByteStream,
        progress: &(dyn Fn(u64) + Send + Sync),
    ) -> Result<FileOutcome, ImportError>;
}
