//! A page of the caller's own feed as `Change` frames.

use std::collections::{HashMap, HashSet};

use contracts::{ChangeItem, NodeKind, NodeState, ThumbState};
use sc_ids::FileHash;

use super::frames::{ChangeFrame, encode_change};
use super::session::{Connection, End, internal};

/// The thumbnail port is asked for at most this many hashes at once (the cap of `POST /thumbnail-states`).
const STATE_BATCH: usize = 1_000;

/// The `Change` frames of one page, in page order, the last of each `seq` batch marked `end`. One thumbnail
/// state call per 1,000 distinct content hashes fills `thumb`.
pub(super) async fn change_frames(
    connection: &Connection,
    epoch: u64,
    items: &[ChangeItem],
) -> Result<Vec<Vec<u8>>, End> {
    let states = thumb_states(connection, items).await?;
    let mut frames = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let end = items.get(index + 1).is_none_or(|next| next.seq != item.seq);
        let frame = ChangeFrame {
            epoch,
            seq: u64::try_from(item.seq).map_err(|error| internal("seq", &error))?,
            node_id: item.node_id,
            folder: item.kind == NodeKind::Folder,
            thumb: item
                .content_hash
                .and_then(|hash| states.get(&hash))
                .map_or(0, |state| thumb_number(*state)),
            name: item.name.clone(),
            parent_id: item.parent_id,
            revision_id: item.revision_id,
            size: item
                .size
                .map(u64::try_from)
                .transpose()
                .map_err(|error| internal("size", &error))?,
            content_hash: item.content_hash.map(FileHash::into_bytes),
            media_type: item.media_type.clone(),
            deleted: item.state == NodeState::Tombstone,
            end,
        };
        frames
            .push(encode_change(&frame).map_err(|error| internal("change did not pack", &error))?);
    }
    Ok(frames)
}

async fn thumb_states(
    connection: &Connection,
    items: &[ChangeItem],
) -> Result<HashMap<FileHash, ThumbState>, End> {
    let mut seen = HashSet::new();
    let hashes: Vec<FileHash> = items
        .iter()
        .filter(|item| item.kind == NodeKind::File && is_media(item))
        .filter_map(|item| item.content_hash)
        .filter(|hash| seen.insert(*hash))
        .collect();
    let mut states = HashMap::with_capacity(hashes.len());
    for batch in hashes.chunks(STATE_BATCH) {
        let part = connection
            .services
            .thumbnail_states
            .states(connection.principal.account_id, batch)
            .await
            .map_err(|error| internal("thumbnail states failed", &error))?;
        states.extend(part);
    }
    Ok(states)
}

pub(super) const fn thumb_number(state: ThumbState) -> u8 {
    match state {
        ThumbState::None => 0,
        ThumbState::Pending => 1,
        ThumbState::Ready => 2,
        ThumbState::Failed => 3,
    }
}

/// A file whose sniffed type is an image or a video is the only kind that has a preview; the same rule as the
/// tree listing's. Without a type (a feed that does not know it) the file is asked about.
fn is_media(item: &ChangeItem) -> bool {
    item.media_type.as_deref().is_none_or(|media| {
        let top = media.split('/').next().unwrap_or_default();
        top.eq_ignore_ascii_case("image") || top.eq_ignore_ascii_case("video")
    })
}
