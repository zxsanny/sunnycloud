//! The frames of `live_edit.md`: one byte for the type, little-endian numbers, and the rest of the message as bytes.

use contracts::{LiveAsk, LiveTell, SaveTrouble};
use uuid::Uuid;

const PROTOCOL: u8 = 1;
const MAX_CURSOR: usize = 256;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum FromClient {
    Ask(LiveAsk),
    Ping,
}

/// `None` for anything that is not in the contract.
pub(super) fn decode(message: &[u8]) -> Option<FromClient> {
    let (kind, fields) = message.split_first()?;
    let ask = match kind {
        0x01 => {
            let (id, state_vector) = fields.split_first_chunk::<16>()?;
            let room_id = Uuid::from_bytes(*id);
            LiveAsk::Join {
                room_id: (!room_id.is_nil()).then_some(room_id),
                state_vector: state_vector.to_vec(),
            }
        }
        0x02 => {
            let (seq, update) = fields.split_first_chunk::<4>()?;
            LiveAsk::Edit {
                seq: u32::from_le_bytes(*seq),
                update: update.to_vec(),
            }
        }
        0x03 if fields.len() <= MAX_CURSOR => LiveAsk::Cursor(fields.to_vec()),
        0x04 if fields.is_empty() => LiveAsk::Save,
        0x05 if fields.is_empty() => return Some(FromClient::Ping),
        _ => return None,
    };
    Some(FromClient::Ask(ask))
}

pub(super) const PONG: [u8; 1] = [0x2A];

/// `None` for the end, which is a close code.
pub(super) fn encode(tell: &LiveTell) -> Option<Vec<u8>> {
    let frame = match tell {
        LiveTell::Hello {
            person,
            may_edit,
            room_id,
            form,
        } => [
            &[0x20, PROTOCOL][..],
            &person.to_le_bytes(),
            &[u8::from(*may_edit)],
            room_id.as_bytes(),
            &[*form],
        ]
        .concat(),
        LiveTell::State(update) => [&[0x21][..], update].concat(),
        LiveTell::Changed(update) => [&[0x22][..], update].concat(),
        LiveTell::Confirmed(seq) => [&[0x23][..], &seq.to_le_bytes()].concat(),
        LiveTell::Refused { seq, why } => {
            [&[0x2B][..], &seq.to_le_bytes(), why.as_bytes()].concat()
        }
        LiveTell::Person {
            person,
            may_edit,
            name,
        } => [
            &[0x24][..],
            &person.to_le_bytes(),
            &[u8::from(*may_edit)],
            name.as_bytes(),
        ]
        .concat(),
        LiveTell::PersonLeft(person) => [&[0x25][..], &person.to_le_bytes()].concat(),
        LiveTell::CursorOf { person, cursor } => {
            [&[0x26][..], &person.to_le_bytes(), cursor].concat()
        }
        LiveTell::Saved { revision_id, copy } => {
            [&[0x27][..], revision_id.as_bytes(), &[u8::from(*copy)]].concat()
        }
        LiveTell::SaveFailed(trouble) => vec![
            0x28,
            match trouble {
                SaveTrouble::NoSpace => 1,
                SaveTrouble::Gone => 2,
                SaveTrouble::Other => 3,
                SaveTrouble::Loss => 4,
            },
        ],
        LiveTell::Rights { may_edit } => vec![0x29, u8::from(*may_edit)],
        LiveTell::End(_) => return None,
    };
    Some(frame)
}
