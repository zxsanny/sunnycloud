//! The activity log for administrators (AZ-4845): the audit rows, newest first, with the people in them named when
//! the page is read. The rows hold ids only; which of them leave the server is decided here.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use contracts::{
    ActivityEntry, ActivityKind, ActivityLog, ActivityPage, ActivityParty, ActivityQuery, Actor,
    AdminError, PeopleDirectory, async_trait,
};
use sc_audit::{AuditEventKind, AuditReader, AuditRow, Recent, StoredValue};
use uuid::Uuid;

use crate::actor::authorize;
use crate::user_admin::SUBJECT_TYPE;

const PAGE_ROWS: u32 = 100;

const SECURITY: &[AuditEventKind] = &[
    AuditEventKind::SignIn,
    AuditEventKind::DeviceApproved,
    AuditEventKind::DeviceRevoked,
    AuditEventKind::SessionRevoked,
    AuditEventKind::RefreshReuse,
    AuditEventKind::AbuseTrip,
];
const SHARING: &[AuditEventKind] = &[
    AuditEventKind::ShareCreated,
    AuditEventKind::ShareRevoked,
    AuditEventKind::ShareAccessed,
    AuditEventKind::FileReceived,
];
const ADMIN: &[AuditEventKind] = &[AuditEventKind::AdminAction, AuditEventKind::AccountDeleted];
const SERVER: &[AuditEventKind] = &[AuditEventKind::ScrubMismatch, AuditEventKind::BlobRepaired];

/// The codes an administrator sees. A new one stays out until it is added here.
const CODES: [&str; 6] = ["action", "limit", "origin", "reason", "role", "scope"];

pub struct ActivityLogImpl {
    reader: AuditReader,
    people: Arc<dyn PeopleDirectory>,
}

impl ActivityLogImpl {
    pub fn new(reader: AuditReader, people: Arc<dyn PeopleDirectory>) -> Self {
        ActivityLogImpl { reader, people }
    }
}

/// `scrub_summary` (a routine check) and `vault_failure` (not among what the owner chose to show, D86) are in no kind.
fn events(kind: Option<ActivityKind>) -> Vec<AuditEventKind> {
    match kind {
        Some(ActivityKind::Security) => SECURITY.to_vec(),
        Some(ActivityKind::Sharing) => SHARING.to_vec(),
        Some(ActivityKind::Admin) => ADMIN.to_vec(),
        Some(ActivityKind::Server) => SERVER.to_vec(),
        None => [SECURITY, SHARING, ADMIN, SERVER].concat(),
    }
}

/// The accounts of a row: who did it, whom it is about, and the member of a team it is about.
struct Parties {
    by: Option<Uuid>,
    about: Option<Uuid>,
    member: Option<Uuid>,
}

fn parties(row: &AuditRow) -> Parties {
    let detail = |name: &str| {
        row.detail
            .iter()
            .flatten()
            .find_map(|(key, value)| match value {
                StoredValue::Id(id) if key == name => Some(*id),
                _ => None,
            })
    };
    let member = detail("member_id");
    // The account an event is about, else the owner of the link a visitor used.
    let account = row
        .subject_id
        .filter(|_| row.subject_type.as_deref() == Some(SUBJECT_TYPE))
        .or_else(|| detail("account_id"));
    let by = row.actor_account_id;
    match account {
        Some(account) => Parties {
            by,
            about: Some(account).filter(|about| Some(*about) != by),
            member,
        },
        None => Parties {
            by,
            // Also the actor: a person who leaves a share, unlike one who removes a public link.
            about: member,
            member: None,
        },
    }
}

fn entry(row: AuditRow, names: &HashMap<Uuid, String>) -> ActivityEntry {
    let party = |id: Uuid| ActivityParty {
        id,
        name: names.get(&id).cloned(),
    };
    let Parties { by, about, member } = parties(&row);
    let mut codes = Vec::new();
    let mut count = None;
    for (key, value) in row.detail.into_iter().flatten() {
        match value {
            StoredValue::Code(code) if CODES.contains(&key.as_str()) => codes.push((key, code)),
            StoredValue::Int(number) if key == "count" => count = Some(number),
            _ => {}
        }
    }
    ActivityEntry {
        id: row.id,
        at: row.at,
        event: row.event.as_str(),
        by: by.map(party),
        about: about.map(party),
        member: member.map(party),
        codes,
        count,
        address: row.ip.filter(|_| row.event == AuditEventKind::AbuseTrip),
    }
}

fn unexpected(error: impl std::error::Error + Send + Sync + 'static) -> AdminError {
    AdminError::Unexpected(Box::new(error))
}

#[async_trait]
impl ActivityLog for ActivityLogImpl {
    async fn page(&self, actor: &Actor, query: ActivityQuery) -> Result<ActivityPage, AdminError> {
        authorize(actor)?;
        let rows = self
            .reader
            .recent(&Recent {
                events: &events(query.kind),
                account: query.person,
                from: query.from,
                to: query.to,
                before: query.before,
                limit: PAGE_ROWS + 1,
            })
            .await
            .map_err(unexpected)?;
        let page = PAGE_ROWS as usize;
        let next = (rows.len() > page).then(|| rows[page - 1].id);
        let rows: Vec<AuditRow> = rows.into_iter().take(page).collect();
        let ids: HashSet<Uuid> = rows
            .iter()
            .map(parties)
            .flat_map(|found| [found.by, found.about, found.member])
            .flatten()
            .collect();
        let ids: Vec<Uuid> = ids.into_iter().collect();
        // The names are no tenant's: the nil account sees no more of the database than any other.
        let names = self
            .people
            .describe(Uuid::nil(), &ids)
            .await
            .map_err(unexpected)?
            .into_iter()
            .map(|person| (person.id, person.name))
            .collect();
        Ok(ActivityPage {
            items: rows.into_iter().map(|row| entry(row, &names)).collect(),
            next,
        })
    }
}
