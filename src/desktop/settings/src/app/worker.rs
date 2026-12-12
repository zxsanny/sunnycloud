//! The thread of the daemon client (15 §5): makes the calls the window asks for and hands the answers back, with
//! everything the daemon says by itself.

use std::io;
use std::time::Instant;

use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::{JoinSet, LocalSet};

use super::{licences, start};
use crate::daemon_client::{ClientConfig, ConnectionState, DaemonClient};
use crate::model::refresh::{INTERVAL, Refresh};
use crate::model::{Effect, Msg, account, attention, folders, rules, settings, status};

/// `post` takes a message to the window. The thread ends when the returned sender is dropped.
pub(super) fn spawn(config: ClientConfig, post: fn(Msg)) -> io::Result<UnboundedSender<Effect>> {
    let (sender, effects) = mpsc::unbounded_channel();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    std::thread::Builder::new()
        .name("daemon-client".to_owned())
        .spawn(move || {
            LocalSet::new().block_on(&runtime, serve(config, effects, post));
            // A start command that still runs goes on without us.
            runtime.shutdown_background();
        })?;
    Ok(sender)
}

async fn serve(config: ClientConfig, mut effects: UnboundedReceiver<Effect>, post: fn(Msg)) {
    let (client, mut events) = DaemonClient::spawn(config);
    let mut connection = client.connection();
    // The first state may have passed already.
    connection.mark_changed();
    let mut refresh = Refresh::new();
    let mut calls = JoinSet::new();
    loop {
        let asks_at = refresh.next();
        tokio::select! {
            effect = effects.recv() => {
                let Some(effect) = effect else { return };
                if effect == Effect::Status {
                    refresh.hold();
                }
                calls.spawn_local(call(client.clone(), effect));
            }
            changed = connection.changed() => {
                if changed.is_err() {
                    return;
                }
                match connection.borrow_and_update().clone() {
                    // Also when the window has not seen the break: a new connection has no subscription.
                    ConnectionState::Connected => post(Msg::Connected),
                    ConnectionState::Down { cause, .. } => {
                        refresh.hold();
                        post(Msg::Disconnected(cause));
                    }
                    ConnectionState::Connecting => refresh.hold(),
                }
            }
            event = events.recv() => {
                let Some(event) = event else { return };
                refresh.heard(Instant::now());
                post(Msg::Status(Ok(event.status)));
            }
            answer = calls.join_next(), if !calls.is_empty() => match answer {
                Some(Ok(Some(msg))) => {
                    if matches!(msg, Msg::Status(_)) && is_connected(&client) {
                        refresh.heard(Instant::now());
                    }
                    post(msg);
                }
                Some(Err(error)) => tracing::error!(%error, "a call to the daemon failed"),
                Some(Ok(None)) | None => {}
            },
            () = sleep_until(asks_at) => {
                refresh.hold();
                calls.spawn_local(call(client.clone(), Effect::Status));
            }
        }
    }
}

fn is_connected(client: &DaemonClient) -> bool {
    *client.connection().borrow() == ConnectionState::Connected
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

/// Makes one call. `None`: the window needs no answer.
async fn call(daemon: DaemonClient, effect: Effect) -> Option<Msg> {
    Some(match effect {
        Effect::Subscribe => {
            // Without events the window asks every 2 s.
            if let Err(error) = daemon.subscribe().await {
                tracing::warn!(%error, "no events from the daemon");
            }
            return None;
        }
        Effect::Status => Msg::Status(daemon.status().await),
        Effect::SetServer(url) => {
            Msg::Account(account::Msg::ServerApplied(daemon.set_server(url).await))
        }
        Effect::LoginStart => Msg::Account(account::Msg::SignInStarted(
            daemon.login_start(device_name()).await,
        )),
        Effect::LoginStatus => Msg::Account(account::Msg::LoginState(daemon.login_status().await)),
        Effect::LoginStatusLater => {
            tokio::time::sleep(INTERVAL).await;
            Msg::Account(account::Msg::LoginState(daemon.login_status().await))
        }
        Effect::Logout => Msg::Account(account::Msg::SignedOut(daemon.logout().await)),
        Effect::ListFolders(ticket, parent, page) => {
            let page = daemon.list_server_folders(parent, page).await;
            Msg::Folders(folders::Msg::Page(ticket, page))
        }
        Effect::AddPair(spec) => Msg::Folders(folders::Msg::Added(daemon.add_pair(spec).await)),
        Effect::PausePair(pair) => {
            Msg::Folders(folders::Msg::Changed(pair, daemon.pause(pair).await))
        }
        Effect::ResumePair(pair) => {
            Msg::Folders(folders::Msg::Changed(pair, daemon.resume(pair).await))
        }
        Effect::RemovePair(pair) => {
            Msg::Folders(folders::Msg::Changed(pair, daemon.remove_pair(pair).await))
        }
        Effect::SetRules(pair, text) => {
            let patch = ipc_schema::PairPatch {
                rules_text: Some(text),
            };
            Msg::Rules(rules::Msg::Saved(
                pair,
                daemon.update_pair(pair, patch).await,
            ))
        }
        Effect::GetSettings => Msg::Settings(settings::Msg::Read(daemon.get_settings().await)),
        Effect::SetSettings(key, patch) => Msg::Settings(settings::Msg::Applied(
            key,
            daemon.set_settings(patch).await,
        )),
        Effect::ListSkipped(ticket, page) => Msg::Lists(status::Msg::Skipped(
            ticket,
            daemon.list_skipped(None, page).await,
        )),
        Effect::ListEscaped(ticket, page) => Msg::Lists(status::Msg::Escaped(
            ticket,
            daemon.list_escaped(None, page).await,
        )),
        Effect::ListProblems(ticket, page) => Msg::Lists(status::Msg::Problems(
            ticket,
            daemon.list_problems(None, page).await,
        )),
        Effect::ResolveHold(pair, decision) => {
            let answer = daemon.resolve_hold(pair, decision).await;
            Msg::Attention(attention::Msg::Decided(pair, answer))
        }
        Effect::StartDaemon => match tokio::task::spawn_blocking(start::daemon).await {
            Ok(Ok(())) => return None,
            Ok(Err(error)) => {
                tracing::warn!(%error, "the daemon was not started");
                Msg::StartFailed
            }
            Err(error) => {
                tracing::error!(%error, "the start of the daemon broke off");
                Msg::StartFailed
            }
        },
        Effect::OpenLicences => match tokio::task::spawn_blocking(licences::open).await {
            Ok(Ok(())) => return None,
            Ok(Err(error)) => {
                tracing::warn!(%error, "the licence file was not opened");
                Msg::LicencesFailed
            }
            Err(error) => {
                tracing::error!(%error, "opening the licence file broke off");
                Msg::LicencesFailed
            }
        },
        // The dialog belongs to the main thread.
        Effect::PickFolder => return None,
    })
}

/// How this computer is called in the user's list of devices.
fn device_name() -> String {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").ok();
    #[cfg(not(windows))]
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").ok();
    let name = name.map(|name| name.trim().to_owned());
    name.filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Computer".to_owned())
}
