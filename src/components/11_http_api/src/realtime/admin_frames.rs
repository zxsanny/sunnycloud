//! The admin block of `realtime.md` (0x60 to 0x7F): an admin page follows the data servers with
//! `WatchDataServers`, and the server pushes each row that changed as `DataServerRow`. Kept apart from `frames.rs`
//! for size; the same packbin rules apply (schemes in a `thread_local!`, plain functions, nothing across an `.await`).

use contracts::{DataServerState, DataServerView};
use packbin::{
    MapScheme, PackError, Value, Values, bytes, flags, group, insert, list, pack, u8, u16, u64,
    unpack, utf8,
};

use super::frames::FrameError;

/// Client to server, first of 0x60 to 0x6F.
pub(super) const WATCH_DATA_SERVERS: u8 = 0x60;
/// Server to client, first of 0x70 to 0x7F.
pub(super) const DATA_SERVER_ROW: u8 = 0x70;

struct Schemes {
    watch: MapScheme,
    row: MapScheme,
}

/// Field ids are the position of a value; a flags anchor is the id of its first member (packbin 0.5.1).
fn schemes() -> Schemes {
    Schemes {
        watch: MapScheme::new(i32::from(WATCH_DATA_SERVERS), vec![u8("watch")]),
        row: MapScheme::new(
            i32::from(DATA_SERVER_ROW),
            vec![
                bytes("id", 16),
                u8("state"),
                u64("added_at"),
                utf8("name"),
                list("confirmed_key_ids", u16("key_id")),
                flags(
                    4,
                    "present",
                    vec![
                        u64("enrolled_at"),
                        u64("revoked_at"),
                        u64("last_contact_at"),
                        u64("bundle_version"),
                        group(8, "needs_new_enrolment", vec![]),
                    ],
                ),
            ],
        ),
    }
}

thread_local! {
    static SCHEMES: Schemes = schemes();
}

/// `WatchDataServers.watch`: 1 starts (or asks for a look at once), 0 stops. Any other value is a bad value.
pub(super) fn decode_watch(message: &[u8]) -> Result<bool, FrameError> {
    let values = SCHEMES
        .with(|schemes| unpack(&schemes.watch, message))
        .map_err(|error| FrameError::Malformed(format!("{error:?}")))?;
    match values.get("watch") {
        Some(Some(Value::U8(0))) => Ok(false),
        Some(Some(Value::U8(1))) => Ok(true),
        other => Err(FrameError::Malformed(format!("watch: {other:?}"))),
    }
}

/// Why a row cannot go on the wire: a value outside the frame's unsigned range (none is expected: times after 1970,
/// positive key ids and bundle versions).
#[derive(Debug, thiserror::Error)]
pub(super) enum RowError {
    #[error("{0} is outside the frame's range")]
    OutOfRange(&'static str),
    #[error("packbin refused the row: {0:?}")]
    Pack(PackError),
}

/// `DataServerRow.state`: 1 waiting for join, 2 enrolled, 3 revoked.
const fn state_number(state: DataServerState) -> u8 {
    match state {
        DataServerState::WaitingForJoin => 1,
        DataServerState::Enrolled => 2,
        DataServerState::Revoked => 3,
    }
}

pub(super) fn encode_data_server_row(row: &DataServerView) -> Result<Vec<u8>, RowError> {
    let micros = |name: &'static str, at: sc_clock::Timestamp| {
        u64::try_from(at.as_unix_micros()).map_err(|_| RowError::OutOfRange(name))
    };
    let mut values = Values::new();
    let mut put = |name: &str, value: Value| insert(&mut values, name, Some(value));
    put("id", Value::Bytes(row.id.as_bytes().to_vec()));
    put("state", Value::U8(state_number(row.state)));
    put("added_at", Value::U64(micros("added_at", row.added_at)?));
    put("name", Value::Str(row.name.clone()));
    let keys = row
        .confirmed_key_ids
        .iter()
        .map(|key| {
            u16::try_from(*key)
                .map(Value::U16)
                .map_err(|_| RowError::OutOfRange("confirmed_key_ids"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    put("confirmed_key_ids", Value::List(keys));
    if let Some(at) = row.enrolled_at {
        put("enrolled_at", Value::U64(micros("enrolled_at", at)?));
    }
    if let Some(at) = row.revoked_at {
        put("revoked_at", Value::U64(micros("revoked_at", at)?));
    }
    if let Some(at) = row.last_contact_at {
        put(
            "last_contact_at",
            Value::U64(micros("last_contact_at", at)?),
        );
    }
    if let Some(version) = row.bundle_version {
        let version = u64::try_from(version).map_err(|_| RowError::OutOfRange("bundle_version"))?;
        put("bundle_version", Value::U64(version));
    }
    if row.needs_new_enrolment {
        put("needs_new_enrolment", Value::U8(1));
    }
    SCHEMES
        .with(|schemes| pack(&schemes.row, &values))
        .map_err(RowError::Pack)
}

#[cfg(test)]
mod tests;
