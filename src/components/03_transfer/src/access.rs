//! Whose tree an upload goes to, and who sends it (ADR-020): the account itself, or a member through a share.

use contracts::{ShareGuard, SharedScope, SharedTree};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(crate) enum Access<'a> {
    Own(Uuid),
    Shared {
        scope: &'a SharedScope,
        tree: &'a dyn SharedTree,
        guard: &'a dyn ShareGuard,
    },
}

impl Access<'_> {
    /// The account whose tree, quota and files the upload uses.
    pub(crate) fn account(self) -> Uuid {
        match self {
            Access::Own(account) => account,
            Access::Shared { scope, .. } => scope.owner(),
        }
    }

    pub(crate) fn sender(self) -> Sender {
        match self {
            Access::Own(account) => Sender {
                account,
                member: None,
            },
            Access::Shared { scope, .. } => Sender {
                account: scope.owner(),
                member: Some(scope.member()),
            },
        }
    }
}

/// The key of sessions, staged files and receipts: the same `client_key` or commit id of two people names two rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sender {
    pub account: Uuid,
    /// The member who sends; `None` for the account itself.
    pub member: Option<Uuid>,
}

impl Sender {
    /// The person whose parallel blocks are counted, in whatever tree they go.
    pub(crate) fn person(self) -> Uuid {
        self.member.unwrap_or(self.account)
    }
}
