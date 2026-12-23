//! 22 live edit: files that several people edit at once (ADR-025, contract `live_edit.md`).

mod ports;
mod room;
mod text;

pub use room::LiveLimits;
pub use text::{EditRefused, NotText, SharedText};
