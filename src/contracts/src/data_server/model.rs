//! Value types of the data server ports.

use std::fmt;

use sc_clock::Timestamp;
use sc_ids::RawToken;
use uuid::Uuid;

use crate::blobstore::RECIPIENT_PUBLIC_KEY_LEN;

/// Where a data server stands. A revoked row is kept for the audit trail; its token and replication login are gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataServerState {
    /// Added on the admin page; its join code has not been exchanged yet.
    WaitingForJoin,
    Enrolled,
    Revoked,
}

/// One data server as the admin sees it. Never a hash, a token or a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataServerView {
    pub id: Uuid,
    pub name: String,
    pub state: DataServerState,
    pub added_at: Timestamp,
    pub enrolled_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub last_contact_at: Option<Timestamp>,
    /// The sealed key bundle version it last confirmed, and the master key ids it confirmed holding.
    pub bundle_version: Option<i64>,
    pub confirmed_key_ids: Vec<i16>,
    /// Enrolled before a restore of an older main database (its enrolment predates the database epoch): its token
    /// is refused and it must enrol again (AC-6 of AZ-4511).
    pub needs_new_enrolment: bool,
}

/// A data server just added: its id and the one-time join code, shown once and stored only as a hash.
#[derive(Debug)]
pub struct AddedDataServer {
    pub id: Uuid,
    pub join_code: RawToken,
    pub join_code_expires_at: Timestamp,
}

/// The public half of the key pair a data server makes at setup: an X-Wing encapsulation key of
/// [`RECIPIENT_PUBLIC_KEY_LEN`] bytes (D11, D17). Its private half never leaves the data server.
#[derive(Clone, PartialEq, Eq)]
pub struct DataServerPublicKey(pub [u8; RECIPIENT_PUBLIC_KEY_LEN]);

impl fmt::Debug for DataServerPublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DataServerPublicKey(..)")
    }
}

/// The result of a join: the data server's own token, returned once and stored only as a hash.
#[derive(Debug)]
pub struct Enrolled {
    pub id: Uuid,
    pub token: RawToken,
}

/// An authenticated data server. `rotated_token` is `Some` when the admin asked for a rotation: minted during this
/// authentication, stored only as a hash, handed to the data server in this answer. The old token stops working when
/// the new one is first used.
#[derive(Debug)]
pub struct DataServerIdentity {
    pub id: Uuid,
    pub rotated_token: Option<RawToken>,
}

/// Who holds a stored file. Today the main server is the only source; other holders are listed later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    Main,
    DataServer(Uuid),
}

/// One file a data server must hold: its id, its stored (encrypted) length, the key id it is wrapped with and
/// who can hand it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedBlob {
    pub blob_id: Uuid,
    pub stored_len: u64,
    pub master_key_id: i16,
    pub holders: Vec<Holder>,
}

/// One page of the wanted list in blob id order; `next` is the id to continue after, `None` at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedPage {
    pub items: Vec<WantedBlob>,
    pub next: Option<Uuid>,
}

/// One file the main server needs repaired: committed, and marked unavailable (damaged or missing) by its reader or
/// scrub. The key id lets a data server pass over a file whose key it does not hold without reading its copy. No
/// length: a repair offers the data server's own verified copy, whose length 04 checks against the record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairNeed {
    pub blob_id: Uuid,
    pub master_key_id: i16,
}

/// One page of the repair needs in blob id order; `next` is the id to continue after, `None` at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairPage {
    pub items: Vec<RepairNeed>,
    pub next: Option<Uuid>,
}
