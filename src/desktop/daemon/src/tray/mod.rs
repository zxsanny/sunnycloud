//! The icon near the clock: the state of the sync, and a menu whose items are calls of [`DaemonControl`]
//! (14 §5, Tray). It keeps no state of its own, and everything works without it.

#[cfg_attr(target_os = "macos", path = "icon_macos.rs")]
mod icon;
#[cfg(any(not(target_os = "macos"), test))]
mod picture;
#[cfg(test)]
mod tests;
mod view;

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use ipc_schema::{DaemonControl, DaemonStatus, PairIdParams, PairState, StatusEvent, StatusSink};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::sync::watch;

pub use view::{Command, Item, View};

/// Why [`Tray::run`] came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The user wants the daemon to end.
    Quit,
    /// There is no icon. It was logged, and the daemon goes on.
    NoTray,
}

#[cfg_attr(
    target_os = "macos",
    allow(dead_code, reason = "no icon on macOS until AZ-3920")
)]
enum Event {
    Chosen(Command),
    Failed(String),
}

/// The icon on the screen; it goes away when this is dropped.
trait Show: Send {
    fn show(&self, view: View);
}

pub struct Tray<D> {
    pub control: Arc<D>,
    /// The program with the settings window.
    pub settings: PathBuf,
}

impl<D: DaemonControl + Send + Sync> Tray<D> {
    pub async fn run(self) -> Ended {
        self.run_with(icon::start, |command| match command {
            Command::OpenFolder(path) => crate::launch::open(path),
            _ => crate::launch::start(&self.settings, &[]),
        })
        .await
    }

    async fn run_with(
        &self,
        start: impl FnOnce(View, UnboundedSender<Event>) -> io::Result<Box<dyn Show>> + Send,
        open: impl Fn(&Command) -> io::Result<()> + Send + Sync,
    ) -> Ended {
        // Subscribed first, so that no change between the two calls is lost. The daemon reports as long as `sink`
        // is there.
        let (sender, mut changes) = watch::channel(None);
        let sink = Arc::new(Latest(sender));
        if let Err(error) = self.control.subscribe(sink.clone()).await {
            return no_tray(&error);
        }
        let mut status = match self.control.status().await {
            Ok(status) => status,
            Err(error) => return no_tray(&error),
        };
        let (sender, mut events) = unbounded_channel();
        let mut shown = View::of(&status);
        let icon = match start(shown.clone(), sender) {
            Ok(icon) => icon,
            Err(error) => return no_tray(&error),
        };
        loop {
            tokio::select! {
                changed = changes.changed() => {
                    if changed.is_err() {
                        return no_tray(&"the daemon reports nothing any more");
                    }
                    let Some(latest) = changes.borrow_and_update().clone() else {
                        continue;
                    };
                    status = latest;
                    let view = View::of(&status);
                    if view != shown {
                        shown = view.clone();
                        icon.show(view);
                    }
                }
                event = events.recv() => match event {
                    Some(Event::Chosen(Command::Quit)) => return Ended::Quit,
                    Some(Event::Chosen(Command::Pause)) => self.pause(&status, true).await,
                    Some(Event::Chosen(Command::Resume)) => self.pause(&status, false).await,
                    Some(Event::Chosen(command)) => {
                        if let Err(error) = open(&command) {
                            tracing::warn!(%error, "a window cannot be opened from the tray");
                        }
                    }
                    Some(Event::Failed(error)) => return no_tray(&error),
                    None => return no_tray(&"the icon is gone"),
                },
            }
        }
    }

    async fn pause(&self, status: &DaemonStatus, pause: bool) {
        for pair in &status.pairs {
            if (pair.state == PairState::Paused) == pause {
                continue;
            }
            let params = PairIdParams {
                pair_id: pair.pair_id,
            };
            let result = if pause {
                self.control.pause(params).await
            } else {
                self.control.resume(params).await
            };
            if let Err(error) = result {
                tracing::warn!(pair_id = ?pair.pair_id, %error, pause, "a choice in the tray was refused");
            }
        }
    }
}

/// Keeps only the newest status: each one is complete.
struct Latest(watch::Sender<Option<DaemonStatus>>);

impl StatusSink for Latest {
    fn send(&self, event: StatusEvent) {
        self.0.send_replace(Some(event.status));
    }
}

fn no_tray(error: &dyn std::fmt::Display) -> Ended {
    tracing::warn!(%error, "no tray icon; sync runs without one");
    Ended::NoTray
}
