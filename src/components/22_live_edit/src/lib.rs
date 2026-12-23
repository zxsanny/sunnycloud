//! 22 live edit: files that several people edit at once (ADR-025, contract `live_edit.md`).

mod text;

pub use text::{EditRefused, NotText, SharedText};
