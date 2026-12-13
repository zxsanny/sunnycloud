//! No icon on macOS yet: AppKit wants it on the main thread, which the daemon does not give it (AZ-3920).

use std::io;

use tokio::sync::mpsc::UnboundedSender;

use super::view::View;
use super::{Event, Show};

pub(super) fn start(_first: View, _events: UnboundedSender<Event>) -> io::Result<Box<dyn Show>> {
    Err(io::ErrorKind::Unsupported.into())
}
