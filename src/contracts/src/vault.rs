//! `VaultService` of 20 (v1.2 proposal). The header is opaque bytes: the server never parses it.

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;
use crate::sharing::SharedScope;

/// Entity tag of a stored header: derived from a digest of its bytes, so equal bytes give equal tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ETag(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedVault {
    pub vault_id: Uuid,
    pub etag: ETag,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultHeader {
    pub header: Vec<u8>,
    pub etag: ETag,
    /// The vault's root folder, returned by the GET route next to the header.
    pub root_node_id: Uuid,
}

/// One of an account's vaults, for a client that does not know it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VaultRef {
    pub vault_id: Uuid,
    pub root_node_id: Uuid,
}

/// The owner's vault as a member of a share of its root reads it (ADR-021): the same header bytes and `ETag`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedVaultHeader {
    pub vault_id: Uuid,
    pub header: VaultHeader,
}

#[derive(Debug, Error)]
pub enum VaultError {
    /// The folder cannot become a vault: it has a live child, is in a vault (or is one) or is shared.
    #[error("vault exists")]
    VaultExists,
    #[error("header too large")]
    HeaderTooLarge,
    /// Unknown, foreign or tombstoned; for `create_vault` also a root that is a file or the account's own root folder.
    #[error("not found")]
    NotFound,
    /// `if_match` differs from the stored header's tag; the stored header is unchanged.
    #[error("precondition failed")]
    PreconditionFailed,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

#[async_trait]
pub trait VaultService: Send + Sync {
    async fn create_vault(
        &self,
        account: Uuid,
        header: &[u8],
        root_node_id: Uuid,
    ) -> Result<CreatedVault, VaultError>;

    /// The account's vaults, oldest first; also those whose folder is in the trash.
    async fn list_vaults(&self, account: Uuid) -> Result<Vec<VaultRef>, VaultError>;

    async fn get_header(&self, account: Uuid, vault_id: Uuid) -> Result<VaultHeader, VaultError>;

    async fn replace_header(
        &self,
        account: Uuid,
        vault_id: Uuid,
        header: &[u8],
        if_match: &ETag,
    ) -> Result<ETag, VaultError>;

    /// Best effort: the report carries ids and time only. `NotFound` for an unknown or foreign vault.
    async fn report_unlock_failure(&self, account: Uuid, vault_id: Uuid) -> Result<(), VaultError>;

    /// The owner's vault header when the item of the opened share is that vault's root; `NotFound` for any other
    /// share (ADR-021). The member never replaces it.
    async fn get_shared_header(&self, scope: &SharedScope)
    -> Result<SharedVaultHeader, VaultError>;

    /// A member's failed unlock of the shared vault: one `vault_failure` event on the owner's vault, with the member
    /// as the actor. `NotFound` as `get_shared_header`.
    async fn report_shared_unlock_failure(&self, scope: &SharedScope) -> Result<(), VaultError>;
}
