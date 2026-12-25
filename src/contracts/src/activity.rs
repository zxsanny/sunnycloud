use std::net::IpAddr;

use async_trait::async_trait;
use sc_clock::Timestamp;
use uuid::Uuid;

use crate::admin::{Actor, AdminError};

/// What an administrator can narrow the activity log to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityKind {
    /// Sign-ins, sessions, devices and limits that were hit.
    Security,
    /// Shares between people, public links and what visitors did with them.
    Sharing,
    /// What administrators and the operator did.
    Admin,
    /// Damaged files the server found or repaired.
    Server,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ActivityQuery {
    /// Who did it, or whom it is about.
    pub person: Option<Uuid>,
    pub kind: Option<ActivityKind>,
    /// Inclusive.
    pub from: Option<Timestamp>,
    /// Exclusive.
    pub to: Option<Timestamp>,
    /// Only entries older than this one: `ActivityPage::next` of the page before.
    pub before: Option<i64>,
}

/// A person or a team; `name` is `None` once the account is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityParty {
    pub id: Uuid,
    pub name: Option<String>,
}

/// One recorded event. It never holds a file name, or the id of a file, a folder or a link (D86, D87).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityEntry {
    pub id: i64,
    pub at: Timestamp,
    pub event: &'static str,
    /// Who did it; `None` for a visitor, the server and its operator.
    pub by: Option<ActivityParty>,
    /// The person or team it is about, when that is not `by`; the same as `by` for a person who leaves a share.
    pub about: Option<ActivityParty>,
    /// The person put into or taken out of the team `about`.
    pub member: Option<ActivityParty>,
    /// Codes such as `action`, `role` and `reason`.
    pub codes: Vec<(String, String)>,
    pub count: Option<i64>,
    /// Only of a limit that was hit.
    pub address: Option<IpAddr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityPage {
    /// Newest first.
    pub items: Vec<ActivityEntry>,
    /// `before` of the next page; `None` on the last one.
    pub next: Option<i64>,
}

/// The activity log as administrators read it (AZ-4845).
#[async_trait]
pub trait ActivityLog: Send + Sync {
    /// `Forbidden` for a caller who may not administer, before anything is read.
    async fn page(&self, actor: &Actor, query: ActivityQuery) -> Result<ActivityPage, AdminError>;
}
