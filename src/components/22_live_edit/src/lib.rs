//! 22 live edit: files that several people edit at once (ADR-025, contract `live_edit.md`). `room.rs` holds the rules,
//! `store.rs` what a room needs from the rest of the server, `service.rs` the rooms of the process.

mod content;
mod excel;
mod journal_repo;
mod office;
mod ports;
mod room;
mod send;
mod service;
mod store;
mod text;
mod wire;
mod word;

pub use room::LiveLimits;
pub use service::LiveRooms;
pub use store::LivePorts;
pub use text::{EditRefused, NotText, SharedText};
