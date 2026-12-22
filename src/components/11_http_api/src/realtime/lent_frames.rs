//! Lent computers on the realtime channel (`realtime.md`, AZ-4745): a person follows their own, an administrator all of
//! them, with `WatchStorageMachines`; the server pushes `StorageMachineRow` and `StorageMachineGone`. The packbin rules
//! of `frames.rs` apply.

use contracts::{StorageMachineState, StorageMachineView};
use packbin::{MapScheme, Value, Values, bytes, flags, group, insert, pack, u8, u64, unpack, utf8};
use sc_clock::Timestamp;
use uuid::Uuid;

use super::admin_frames::RowError;
use super::frames::FrameError;

pub(super) const WATCH_STORAGE_MACHINES: u8 = 0x61;
pub(super) const STORAGE_MACHINE_ROW: u8 = 0x71;
pub(super) const STORAGE_MACHINE_GONE: u8 = 0x72;

/// Whose computers a socket follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Whose {
    Own,
    Everybody,
}

struct Schemes {
    watch: MapScheme,
    row: MapScheme,
    gone: MapScheme,
}

fn schemes() -> Schemes {
    Schemes {
        watch: MapScheme::new(i32::from(WATCH_STORAGE_MACHINES), vec![u8("whose")]),
        row: MapScheme::new(
            i32::from(STORAGE_MACHINE_ROW),
            vec![
                bytes("id", 16),
                bytes("account_id", 16),
                u8("state"),
                u64("added_at"),
                utf8("name"),
                u64("files"),
                u64("proven_files"),
                u64("proven_bytes"),
                u64("giving_back"),
                flags(
                    9,
                    "present",
                    vec![
                        u64("joined_at"),
                        u64("removed_at"),
                        u64("last_contact_at"),
                        u64("limit_bytes"),
                        u64("used_bytes"),
                        u64("free_bytes"),
                        group(15, "needs_new_join", vec![]),
                    ],
                ),
            ],
        ),
        gone: MapScheme::new(i32::from(STORAGE_MACHINE_GONE), vec![bytes("id", 16)]),
    }
}

thread_local! {
    static SCHEMES: Schemes = schemes();
}

/// `whose`: 0 stops (`None`), 1 the person's own, 2 everybody's. Any other value is a bad value.
pub(super) fn decode_watch(message: &[u8]) -> Result<Option<Whose>, FrameError> {
    let values = SCHEMES
        .with(|schemes| unpack(&schemes.watch, message))
        .map_err(|error| FrameError::Malformed(format!("{error:?}")))?;
    match values.get("whose") {
        Some(Some(Value::U8(0))) => Ok(None),
        Some(Some(Value::U8(1))) => Ok(Some(Whose::Own)),
        Some(Some(Value::U8(2))) => Ok(Some(Whose::Everybody)),
        other => Err(FrameError::Malformed(format!("whose: {other:?}"))),
    }
}

/// `state`: 1 waiting for its join, 2 joined, 3 removed.
const fn state_number(state: StorageMachineState) -> u8 {
    match state {
        StorageMachineState::WaitingForJoin => 1,
        StorageMachineState::Joined => 2,
        StorageMachineState::Removed => 3,
    }
}

pub(super) fn encode_row(row: &StorageMachineView) -> Result<Vec<u8>, RowError> {
    let micros = |name: &'static str, at: Timestamp| {
        u64::try_from(at.as_unix_micros())
            .map(Value::U64)
            .map_err(|_| RowError::OutOfRange(name))
    };
    let mut values = Values::new();
    let mut put = |name: &str, value: Value| insert(&mut values, name, Some(value));
    put("id", Value::Bytes(row.id.as_bytes().to_vec()));
    put(
        "account_id",
        Value::Bytes(row.account_id.as_bytes().to_vec()),
    );
    put("state", Value::U8(state_number(row.state)));
    put("added_at", micros("added_at", row.added_at)?);
    put("name", Value::Str(row.name.clone()));
    put("files", Value::U64(row.copies.files));
    put("proven_files", Value::U64(row.copies.proven_files));
    put("proven_bytes", Value::U64(row.copies.proven_bytes));
    put("giving_back", Value::U64(row.copies.giving_back));
    for (name, at) in [
        ("joined_at", row.joined_at),
        ("removed_at", row.removed_at),
        ("last_contact_at", row.last_contact_at),
    ] {
        if let Some(at) = at {
            put(name, micros(name, at)?);
        }
    }
    if let Some(space) = row.space {
        put("limit_bytes", Value::U64(space.limit));
        put("used_bytes", Value::U64(space.used));
        put("free_bytes", Value::U64(space.free));
    }
    if row.needs_new_join {
        put("needs_new_join", Value::U8(1));
    }
    SCHEMES
        .with(|schemes| pack(&schemes.row, &values))
        .map_err(RowError::Pack)
}

pub(super) fn encode_gone(id: Uuid) -> Result<Vec<u8>, RowError> {
    let mut values = Values::new();
    insert(
        &mut values,
        "id",
        Some(Value::Bytes(id.as_bytes().to_vec())),
    );
    SCHEMES
        .with(|schemes| pack(&schemes.gone, &values))
        .map_err(RowError::Pack)
}

#[cfg(test)]
mod tests;
