//! The frames of `realtime.md`: their packbin schemes and the two conversions the connection needs, a client frame
//! from bytes and a server frame to bytes.
//!
//! packbin's `MapScheme` and `Values` are not `Send` (they hold `Rc<str>`), so the schemes live in a
//! `thread_local!` and every conversion is a plain function: no scheme or value ever crosses an `.await`.

use packbin::{
    MapScheme, PackError, UnpackError, Value, Values, bytes, flags, group, insert, pack, u8, u16,
    u32, u64, unpack, utf8,
};
use uuid::Uuid;

use super::admin_frames::{DATA_SERVER_ROW, WATCH_DATA_SERVERS, decode_watch};
use super::lent_frames::{
    self, STORAGE_MACHINE_GONE, STORAGE_MACHINE_ROW, WATCH_STORAGE_MACHINES, Whose,
};

pub(super) const SUBSCRIBE: u8 = 0x01;
pub(super) const PING: u8 = 0x02;
pub(super) const OPEN_SHARED: u8 = 0x10;
pub(super) const CLOSE_SHARED: u8 = 0x11;
pub(super) const HELLO: u8 = 0x20;
pub(super) const CHANGE: u8 = 0x21;
pub(super) const THUMB_STATE: u8 = 0x22;
pub(super) const RESET: u8 = 0x23;
pub(super) const PONG: u8 = 0x24;
pub(super) const SHARED_OPENED: u8 = 0x30;
pub(super) const SHARED_CHANGE: u8 = 0x31;
pub(super) const SHARED_GONE: u8 = 0x32;
pub(super) const SHARED_ENDED: u8 = 0x33;
pub(super) const SHARED_THUMB: u8 = 0x34;

/// The version in `Hello`; a released frame never changes its field list (`realtime.md`).
pub(super) const PROTOCOL_VERSION: u16 = 1;

/// A frame the client may send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClientFrame {
    Subscribe {
        epoch: u64,
        seq: u64,
    },
    Ping {
        nonce: u32,
    },
    OpenShared {
        share_id: Uuid,
        folder_id: Uuid,
    },
    CloseShared {
        folder_id: Uuid,
    },
    /// `true` starts following the data servers (or asks for a look at once), `false` stops.
    WatchDataServers {
        watch: bool,
    },
    /// Starts following lent computers (or asks for a look at once); `None` stops.
    WatchStorageMachines {
        whose: Option<Whose>,
    },
}

/// Why a client message is not a frame. Each is a close 1002 whose reason is a fixed word, never the bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum FrameError {
    Empty,
    /// The first byte numbers no frame at all.
    UnknownType(u8),
    /// A frame number the server sends, never the client.
    ServerOnlyType(u8),
    /// packbin refused the bytes; the text is its `Debug`, for the log only.
    Malformed(String),
}

impl FrameError {
    pub(super) const fn reason(&self) -> &'static str {
        match self {
            Self::Empty => "empty frame",
            Self::UnknownType(_) => "unknown frame type",
            Self::ServerOnlyType(_) => "server frame type",
            Self::Malformed(_) => "malformed frame",
        }
    }
}

/// `Reset.reason`: the three `ResyncReason` values of `GET /changes`, and a connection that lost pushed events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResetReason {
    EpochChanged = 1,
    BelowPurgeHorizon = 2,
    CursorAhead = 3,
    /// Pushed events were dropped for this connection.
    Lagged = 4,
}

/// `SharedEnded.reason`: why a shared folder is not followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EndReason {
    /// The share was ended, or there is none with this id for the caller.
    ShareOver = 1,
    /// Not a folder of the share, or not any more.
    FolderGone = 2,
    /// More items than the server remembers; the page works without live updates.
    TooLarge = 3,
}

/// One item of an open shared folder, as `SharedChange` carries it. It has no parent: that is the open folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SharedItem {
    pub folder_id: Uuid,
    pub seq: u64,
    pub node_id: Uuid,
    pub folder: bool,
    pub thumb: u8,
    pub name: String,
    pub revision_id: Option<Uuid>,
    pub size: Option<u64>,
    pub content_hash: Option<[u8; 32]>,
    pub media_type: Option<String>,
}

/// One node's latest state, as `Change` carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChangeFrame {
    pub epoch: u64,
    pub seq: u64,
    pub node_id: Uuid,
    pub folder: bool,
    pub thumb: u8,
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub revision_id: Option<Uuid>,
    pub size: Option<u64>,
    pub content_hash: Option<[u8; 32]>,
    pub media_type: Option<String>,
    pub deleted: bool,
    pub end: bool,
}

struct Schemes {
    subscribe: MapScheme,
    ping: MapScheme,
    hello: MapScheme,
    change: MapScheme,
    thumb_state: MapScheme,
    reset: MapScheme,
    pong: MapScheme,
    open_shared: MapScheme,
    close_shared: MapScheme,
    shared_opened: MapScheme,
    shared_change: MapScheme,
    shared_gone: MapScheme,
    shared_ended: MapScheme,
    shared_thumb: MapScheme,
}

/// Field ids are the position of a value; a flags anchor is the id of its first member (packbin 0.5.1).
fn schemes() -> Schemes {
    Schemes {
        subscribe: MapScheme::new(i32::from(SUBSCRIBE), vec![u64("epoch"), u64("seq")]),
        ping: MapScheme::new(i32::from(PING), vec![u32("nonce")]),
        hello: MapScheme::new(
            i32::from(HELLO),
            vec![
                u16("version"),
                u16("ping_interval_s"),
                u32("max_client_frame"),
            ],
        ),
        change: MapScheme::new(
            i32::from(CHANGE),
            vec![
                u64("epoch"),
                u64("seq"),
                bytes("node_id", 16),
                u8("kind"),
                u8("thumb"),
                utf8("name"),
                flags(
                    6,
                    "present",
                    vec![
                        bytes("parent_id", 16),
                        bytes("revision_id", 16),
                        u64("size"),
                        bytes("content_hash", 32),
                        utf8("media_type"),
                        group(11, "deleted", vec![]),
                        group(12, "end", vec![]),
                    ],
                ),
            ],
        ),
        thumb_state: MapScheme::new(
            i32::from(THUMB_STATE),
            vec![bytes("content_hash", 32), u8("state")],
        ),
        reset: MapScheme::new(
            i32::from(RESET),
            vec![u8("reason"), u64("epoch"), u64("seq")],
        ),
        pong: MapScheme::new(i32::from(PONG), vec![u32("nonce")]),
        open_shared: MapScheme::new(
            i32::from(OPEN_SHARED),
            vec![bytes("share_id", 16), bytes("folder_id", 16)],
        ),
        close_shared: MapScheme::new(i32::from(CLOSE_SHARED), vec![bytes("folder_id", 16)]),
        shared_opened: MapScheme::new(i32::from(SHARED_OPENED), vec![bytes("folder_id", 16)]),
        shared_change: MapScheme::new(
            i32::from(SHARED_CHANGE),
            vec![
                bytes("folder_id", 16),
                u64("seq"),
                bytes("node_id", 16),
                u8("kind"),
                u8("thumb"),
                utf8("name"),
                flags(
                    6,
                    "present",
                    vec![
                        bytes("revision_id", 16),
                        u64("size"),
                        bytes("content_hash", 32),
                        utf8("media_type"),
                    ],
                ),
            ],
        ),
        shared_gone: MapScheme::new(
            i32::from(SHARED_GONE),
            vec![bytes("folder_id", 16), bytes("node_id", 16), u64("seq")],
        ),
        shared_ended: MapScheme::new(
            i32::from(SHARED_ENDED),
            vec![bytes("folder_id", 16), u8("reason")],
        ),
        shared_thumb: MapScheme::new(
            i32::from(SHARED_THUMB),
            vec![
                bytes("folder_id", 16),
                bytes("content_hash", 32),
                u8("state"),
            ],
        ),
    }
}

thread_local! {
    static SCHEMES: Schemes = schemes();
}

/// The client frame in `message`.
pub(super) fn decode_client(message: &[u8]) -> Result<ClientFrame, FrameError> {
    let Some(&number) = message.first() else {
        return Err(FrameError::Empty);
    };
    SCHEMES.with(|schemes| match number {
        SUBSCRIBE => {
            let values = read(&schemes.subscribe, message)?;
            Ok(ClientFrame::Subscribe {
                epoch: number_u64(&values, "epoch")?,
                seq: number_u64(&values, "seq")?,
            })
        }
        PING => {
            let values = read(&schemes.ping, message)?;
            Ok(ClientFrame::Ping {
                nonce: number_u32(&values, "nonce")?,
            })
        }
        OPEN_SHARED => {
            let values = read(&schemes.open_shared, message)?;
            Ok(ClientFrame::OpenShared {
                share_id: id(&values, "share_id")?,
                folder_id: id(&values, "folder_id")?,
            })
        }
        CLOSE_SHARED => {
            let values = read(&schemes.close_shared, message)?;
            Ok(ClientFrame::CloseShared {
                folder_id: id(&values, "folder_id")?,
            })
        }
        WATCH_DATA_SERVERS => Ok(ClientFrame::WatchDataServers {
            watch: decode_watch(message)?,
        }),
        WATCH_STORAGE_MACHINES => Ok(ClientFrame::WatchStorageMachines {
            whose: lent_frames::decode_watch(message)?,
        }),
        HELLO..=0x3f | DATA_SERVER_ROW | STORAGE_MACHINE_ROW | STORAGE_MACHINE_GONE => {
            Err(FrameError::ServerOnlyType(number))
        }
        _ => Err(FrameError::UnknownType(number)),
    })
}

pub(super) fn encode_hello(
    ping_interval_s: u16,
    max_client_frame: u32,
) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        insert(&mut values, "version", Some(Value::U16(PROTOCOL_VERSION)));
        insert(
            &mut values,
            "ping_interval_s",
            Some(Value::U16(ping_interval_s)),
        );
        insert(
            &mut values,
            "max_client_frame",
            Some(Value::U32(max_client_frame)),
        );
        pack(&schemes.hello, &values)
    })
}

pub(super) fn encode_pong(nonce: u32) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        insert(&mut values, "nonce", Some(Value::U32(nonce)));
        pack(&schemes.pong, &values)
    })
}

pub(super) fn encode_thumb_state(content_hash: [u8; 32], state: u8) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        insert(
            &mut values,
            "content_hash",
            Some(Value::Bytes(content_hash.to_vec())),
        );
        insert(&mut values, "state", Some(Value::U8(state)));
        pack(&schemes.thumb_state, &values)
    })
}

pub(super) fn encode_reset(
    reason: ResetReason,
    epoch: u64,
    seq: u64,
) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        insert(&mut values, "reason", Some(Value::U8(reason as u8)));
        insert(&mut values, "epoch", Some(Value::U64(epoch)));
        insert(&mut values, "seq", Some(Value::U64(seq)));
        pack(&schemes.reset, &values)
    })
}

pub(super) fn encode_change(frame: &ChangeFrame) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        let mut put = |name: &str, value: Value| insert(&mut values, name, Some(value));
        put("epoch", Value::U64(frame.epoch));
        put("seq", Value::U64(frame.seq));
        put("node_id", Value::Bytes(frame.node_id.as_bytes().to_vec()));
        put("kind", Value::U8(u8::from(frame.folder)));
        put("thumb", Value::U8(frame.thumb));
        put("name", Value::Str(frame.name.clone()));
        if let Some(id) = frame.parent_id {
            put("parent_id", Value::Bytes(id.as_bytes().to_vec()));
        }
        if let Some(id) = frame.revision_id {
            put("revision_id", Value::Bytes(id.as_bytes().to_vec()));
        }
        if let Some(size) = frame.size {
            put("size", Value::U64(size));
        }
        if let Some(hash) = frame.content_hash {
            put("content_hash", Value::Bytes(hash.to_vec()));
        }
        if let Some(media_type) = &frame.media_type {
            put("media_type", Value::Str(media_type.clone()));
        }
        if frame.deleted {
            put("deleted", Value::U8(1));
        }
        if frame.end {
            put("end", Value::U8(1));
        }
        pack(&schemes.change, &values)
    })
}

pub(super) fn encode_shared_opened(folder_id: Uuid) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        insert(&mut values, "folder_id", Some(id_value(folder_id)));
        pack(&schemes.shared_opened, &values)
    })
}

pub(super) fn encode_shared_change(item: &SharedItem) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        let mut put = |name: &str, value: Value| insert(&mut values, name, Some(value));
        put("folder_id", id_value(item.folder_id));
        put("seq", Value::U64(item.seq));
        put("node_id", id_value(item.node_id));
        put("kind", Value::U8(u8::from(item.folder)));
        put("thumb", Value::U8(item.thumb));
        put("name", Value::Str(item.name.clone()));
        if let Some(id) = item.revision_id {
            put("revision_id", id_value(id));
        }
        if let Some(size) = item.size {
            put("size", Value::U64(size));
        }
        if let Some(hash) = item.content_hash {
            put("content_hash", Value::Bytes(hash.to_vec()));
        }
        if let Some(media_type) = &item.media_type {
            put("media_type", Value::Str(media_type.clone()));
        }
        pack(&schemes.shared_change, &values)
    })
}

pub(super) fn encode_shared_gone(
    folder_id: Uuid,
    node_id: Uuid,
    seq: u64,
) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        insert(&mut values, "folder_id", Some(id_value(folder_id)));
        insert(&mut values, "node_id", Some(id_value(node_id)));
        insert(&mut values, "seq", Some(Value::U64(seq)));
        pack(&schemes.shared_gone, &values)
    })
}

pub(super) fn encode_shared_ended(
    folder_id: Uuid,
    reason: EndReason,
) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        insert(&mut values, "folder_id", Some(id_value(folder_id)));
        insert(&mut values, "reason", Some(Value::U8(reason as u8)));
        pack(&schemes.shared_ended, &values)
    })
}

pub(super) fn encode_shared_thumb(
    folder_id: Uuid,
    content_hash: [u8; 32],
    state: u8,
) -> Result<Vec<u8>, PackError> {
    SCHEMES.with(|schemes| {
        let mut values = Values::new();
        insert(&mut values, "folder_id", Some(id_value(folder_id)));
        let hash = Value::Bytes(content_hash.to_vec());
        insert(&mut values, "content_hash", Some(hash));
        insert(&mut values, "state", Some(Value::U8(state)));
        pack(&schemes.shared_thumb, &values)
    })
}

fn id_value(id: Uuid) -> Value {
    Value::Bytes(id.as_bytes().to_vec())
}

fn read(scheme: &MapScheme, message: &[u8]) -> Result<Values, FrameError> {
    unpack(scheme, message)
        .map_err(|error: UnpackError| FrameError::Malformed(format!("{error:?}")))
}

fn number_u64(values: &Values, name: &str) -> Result<u64, FrameError> {
    match values.get(name) {
        Some(Some(Value::U64(number))) => Ok(*number),
        other => Err(FrameError::Malformed(format!("{name}: {other:?}"))),
    }
}

fn number_u32(values: &Values, name: &str) -> Result<u32, FrameError> {
    match values.get(name) {
        Some(Some(Value::U32(number))) => Ok(*number),
        other => Err(FrameError::Malformed(format!("{name}: {other:?}"))),
    }
}

fn id(values: &Values, name: &str) -> Result<Uuid, FrameError> {
    match values.get(name) {
        Some(Some(Value::Bytes(raw))) => {
            Uuid::from_slice(raw).map_err(|error| FrameError::Malformed(format!("{name}: {error}")))
        }
        other => Err(FrameError::Malformed(format!("{name}: {other:?}"))),
    }
}

#[cfg(test)]
mod tests;
