//! Whose tree an upload goes to, and who sends it (ADR-020, ADR-027): the account itself, a member through a share, or a
//! visitor through an upload link.

use std::sync::Arc;

use contracts::{ShareGuard, SharedScope, SharedTree, UploadLinkGuard, UploadLinkScope};
use sc_clock::Timestamp;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(crate) enum Access<'a> {
    Own(Uuid),
    Shared {
        scope: &'a SharedScope,
        tree: &'a dyn SharedTree,
        guard: &'a dyn ShareGuard,
    },
    Link {
        scope: &'a UploadLinkScope,
        guard: &'a Arc<dyn UploadLinkGuard>,
    },
}

impl Access<'_> {
    /// The account whose tree, quota and files the upload uses.
    pub(crate) fn account(self) -> Uuid {
        match self {
            Access::Own(account) => account,
            Access::Shared { scope, .. } => scope.owner(),
            Access::Link { scope, .. } => scope.owner,
        }
    }

    pub(crate) fn sender(self) -> Sender {
        match self {
            Access::Own(account) => Sender {
                account,
                member: None,
                ends_at: None,
            },
            Access::Shared { scope, .. } => Sender {
                account: scope.owner(),
                member: Some(scope.member()),
                ends_at: None,
            },
            Access::Link { scope, .. } => Sender {
                account: scope.owner,
                member: Some(scope.link_id),
                ends_at: Some(scope.expires_at),
            },
        }
    }
}

/// The key of sessions, staged files and receipts: the same `client_key` or commit id of two people names two rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sender {
    pub account: Uuid,
    /// The member who sends, or the upload link; `None` for the account itself.
    pub member: Option<Uuid>,
    /// When the upload link expires; no upload through it lasts longer.
    pub ends_at: Option<Timestamp>,
}

impl Sender {
    /// The person (or link) whose parallel blocks are counted, in whatever tree they go.
    pub(crate) fn person(self) -> Uuid {
        self.member.unwrap_or(self.account)
    }
}
