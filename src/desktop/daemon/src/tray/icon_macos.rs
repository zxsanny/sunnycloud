//! The icon in the menu bar. AppKit keeps it to the main thread, which [`crate::main_thread`] gives to the loop of
//! the application; the daemon runs beside it and hands each view over.

use std::cell::RefCell;

use dispatch2::DispatchQueue;
use tokio::sync::mpsc::UnboundedSender;
use tray_icon::TrayIcon;
use tray_icon::menu::MenuEvent;

use super::menu;
use super::view::{Command, View};
use super::{Event, Show};

thread_local! {
    /// Only the main thread touches it.
    static ICON: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
}

/// Shows the icon. What the user chooses, and a failure, arrive at `events`.
pub(super) fn start(first: View, events: UnboundedSender<Event>) -> std::io::Result<Box<dyn Show>> {
    let chosen = events.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Some(command) = Command::parse(event.id.as_ref()) {
            // Nobody listens any more when the daemon ends.
            let _ended = chosen.send(Event::Chosen(command));
        }
    }));
    DispatchQueue::main().exec_async(move || match menu::icon(&first) {
        Ok(icon) => ICON.set(Some(icon)),
        Err(error) => {
            let _ended = events.send(Event::Failed(error.to_string()));
        }
    });
    Ok(Box::new(MenuBarIcon))
}

struct MenuBarIcon;

impl Show for MenuBarIcon {
    fn show(&self, view: View) {
        DispatchQueue::main().exec_async(move || {
            ICON.with_borrow(|icon| {
                if let Some(icon) = icon
                    && let Err(error) = menu::update(icon, &view)
                {
                    tracing::warn!(%error, "the menu bar icon does not show the new state");
                }
            });
        });
    }
}

impl Drop for MenuBarIcon {
    fn drop(&mut self) {
        DispatchQueue::main().exec_async(|| ICON.set(None));
    }
}
