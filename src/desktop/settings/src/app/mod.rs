//! The running window: Slint on the main thread, the daemon client on its own thread (15 §5), one window per user.
//! This module only puts the parts together; what the window does is in `model`.

mod dialog;
mod instance;
mod licences;
mod log;
mod start;
mod view;
mod wires;
mod worker;

use std::cell::RefCell;
use std::process::ExitCode;

use slint::{CloseRequestResponse, ComponentHandle};
use tokio::sync::mpsc::UnboundedSender;

use crate::daemon_client::{ClientConfig, LocateError};
use crate::model::{Effect, Model, Msg};
use instance::Instance;

mod ui {
    #![allow(clippy::all, clippy::let_underscore_must_use)]
    slint::include_modules!();
}

#[derive(Debug, thiserror::Error)]
enum StartError {
    #[error(transparent)]
    Locate(#[from] LocateError),
    #[error("the lock of the window: {0}")]
    Instance(std::io::Error),
    #[error("the log: {0}")]
    Log(std::io::Error),
    #[error("the daemon client: {0}")]
    Worker(std::io::Error),
    #[error("the window: {0}")]
    Window(#[from] slint::PlatformError),
}

pub fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "the settings window did not start");
            eprintln!("sunnycloud-settings: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), StartError> {
    // Before anything else: the second start of a user ends here.
    let Some(instance) = Instance::acquire().map_err(StartError::Instance)? else {
        return Ok(());
    };
    log::init().map_err(StartError::Log)?;
    let config = ClientConfig::for_current_user()?;

    let window = ui::App::new()?;
    let effects = worker::spawn(config, post).map_err(StartError::Worker)?;
    wires::connect(&window);
    window.window().on_close_requested(|| {
        // Kept only until the loop ends.
        if let Err(error) = slint::quit_event_loop() {
            tracing::error!(%error, "the window did not close");
        }
        CloseRequestResponse::HideWindow
    });
    view::about(&window);
    OPEN.set(Some(Open {
        window: window.clone_strong(),
        model: RefCell::default(),
        shown: RefCell::default(),
        effects,
    }));
    use_system_mono();
    instance.on_second_start(|| with_open(|open| bring_forward(&open.window)));

    window.show()?;
    tracing::info!("opened");
    // Bringing the window forward hides it for a moment, which must not end the loop.
    let ended = slint::run_event_loop_until_quit();
    OPEN.set(None);
    tracing::info!("closed");
    Ok(ended?)
}

/// What belongs to the window, on the main thread.
struct Open {
    window: ui::App,
    model: RefCell<Model>,
    shown: RefCell<view::Shown>,
    effects: UnboundedSender<Effect>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

/// Runs `act` on the main thread, from any thread. Does nothing after the window was closed.
fn with_open(act: impl FnOnce(&Open) + Send + 'static) {
    let on_main = move || {
        OPEN.with_borrow(|open| {
            if let Some(open) = open {
                act(open);
            }
        });
    };
    if let Err(error) = slint::invoke_from_event_loop(on_main) {
        tracing::debug!(%error, "the window is closed");
    }
}

/// Hands a message to the window, from any thread.
fn post(msg: Msg) {
    with_open(move |open| open.handle(msg));
}

/// For what the user types: the model has to know it before the next key comes, or it would put an older text back
/// into the field. Only for callbacks that the window's own changes never call.
fn at_once(msg: Msg) {
    OPEN.with_borrow(|open| {
        if let Some(open) = open {
            open.handle(msg);
        }
    });
}

impl Open {
    fn handle(&self, msg: Msg) {
        let effects = self.model.borrow_mut().update(msg);
        for effect in effects {
            if effect == Effect::PickFolder {
                dialog::pick_folder(&self.window);
            } else if self.effects.send(effect).is_err() {
                tracing::error!("the daemon client has ended");
            }
        }
        self.shown
            .borrow_mut()
            .show(&self.window, &self.model.borrow());
    }
}

/// Codes and patterns are shown in the fixed-width font the user's system has for it.
fn use_system_mono() {
    #[cfg(target_os = "linux")]
    std::thread::spawn(|| {
        let mut ask = std::process::Command::new("fc-match");
        match ask.args(["--format=%{family[0]}", "monospace"]).output() {
            Ok(answer) => {
                let family = String::from_utf8_lossy(&answer.stdout).into_owned();
                with_open(move |open| open.window.global::<ui::Theme>().set_mono(family.into()));
            }
            Err(error) => tracing::info!(%error, "no fixed-width font"),
        }
    });
}

fn bring_forward(window: &ui::App) {
    let window = window.window();
    window.set_minimized(false);
    #[cfg(windows)]
    instance::to_the_front(&window.window_handle());
    // A Wayland program may not raise its own window, but a new one comes up in front.
    #[cfg(not(windows))]
    if let Err(error) = window.hide().and_then(|()| window.show()) {
        tracing::warn!(%error, "the window was not brought forward");
    }
}
