use std::sync::Mutex;
use std::time::Duration;

use ipc_schema::{AccountView, HoldKind, HoldView, NodeId, PairId, PairView};
use tokio::time::timeout;

use super::*;
use crate::ipc::tests::fake::FakeDaemon;

const NODE: &str = "0190f3b0-7c2e-7a41-9d5e-2b6c8a1f4e30";

fn pair(id: i64, root: &str, state: PairState) -> PairView {
    PairView {
        pair_id: PairId(id),
        local_root: root.to_owned(),
        server_node_id: NodeId::parse(NODE).expect("id"),
        state,
        rules_text: String::new(),
    }
}

fn hold(id: i64) -> HoldView {
    HoldView {
        pair_id: PairId(id),
        kind: HoldKind::MassDelete,
        local_deletes: 300,
        remote_deletes: 0,
    }
}

fn status(pairs: Vec<PairView>) -> DaemonStatus {
    DaemonStatus {
        server_url: None,
        account: Some(AccountView {
            account_id: "acct-1".to_owned(),
        }),
        pairs,
        skipped_count: 0,
        escaped_count: 0,
        problem_count: 0,
        holds: Vec::new(),
        update_available: None,
        access_denied: Vec::new(),
        watcher_degraded: Vec::new(),
    }
}

fn texts(items: &[Item]) -> Vec<&str> {
    let text = |item| match item {
        &Item::Separator => None,
        Item::Text(text) | Item::Choice { text, .. } | Item::More { text, .. } => {
            Some(text.as_str())
        }
    };
    items.iter().filter_map(text).collect()
}

/// An icon that only remembers what it was told to show.
#[derive(Clone, Default)]
struct Screen(Arc<Mutex<Vec<View>>>);

impl Show for Screen {
    fn show(&self, view: View) {
        self.0.lock().expect("views").push(view);
    }
}

impl Screen {
    fn last_menu(&self) -> Vec<String> {
        let views = self.0.lock().expect("views");
        let menu = views.last().map(|view| view.menu.clone());
        let menu = menu.unwrap_or_default();
        texts(&menu).into_iter().map(str::to_owned).collect()
    }

    async fn wait_for(&self, text: &str) {
        let shown = async {
            while !self.last_menu().iter().any(|item| item == text) {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        };
        timeout(Duration::from_secs(10), shown).await.expect(text);
    }
}

fn tray(daemon: &Arc<FakeDaemon>) -> Tray<FakeDaemon> {
    Tray {
        control: Arc::clone(daemon),
        settings: "/nowhere/sunnycloud-settings".into(),
    }
}

#[test]
fn the_tooltip_names_the_state_and_the_folders_with_a_problem() {
    // Arrange
    let mut status = status(vec![
        pair(1, "/home/u/Documents", PairState::Active),
        pair(2, r"C:\Users\u\Photos", PairState::HoldMassDelete),
        pair(3, "/home/u/Music", PairState::Active),
    ]);
    status.watcher_degraded = vec![PairId(1)];
    status.access_denied = vec![PairId(2)];
    status.holds = vec![hold(2)];

    // Act
    let view = View::of(&status);

    // Assert
    assert_eq!(
        view.tooltip,
        "sunnycloud · Syncing · 1 waiting for you · Photos: no access · Documents: rescan only"
    );
    assert_eq!(
        texts(&view.menu),
        [
            "Syncing · 1 waiting for you",
            "Photos: access denied: allow access in System Settings",
            "Pause sync",
            "Open settings",
            "Open folder",
            "Pending holds (1)…",
            "Quit sunnycloud",
        ]
    );
}

#[test]
fn a_refused_folder_says_what_to_do_and_is_not_shown_as_a_hold() {
    // Arrange: the daemon also holds a refused pair as root missing (14 §5).
    let mut status = status(vec![pair(1, "/Users/ann/Photos", PairState::RootMissing)]);
    status.access_denied = vec![PairId(1)];
    status.holds = vec![HoldView {
        pair_id: PairId(1),
        kind: HoldKind::RootMissing,
        local_deletes: 0,
        remote_deletes: 0,
    }];

    // Act
    let view = View::of(&status);

    // Assert
    let menu = texts(&view.menu);
    assert_eq!(menu.first(), Some(&"Syncing"));
    assert!(menu.contains(&"Photos: access denied: allow access in System Settings"));
    assert!(menu.iter().all(|text| !text.starts_with("Pending holds")));
}

#[test]
fn a_long_tooltip_is_cut_to_what_windows_shows() {
    // Arrange
    let root = format!("/home/u/{}", "🎵".repeat(80));
    let mut status = status(vec![pair(1, &root, PairState::Active)]);
    status.watcher_degraded = vec![PairId(1)];

    // Act
    let tooltip = View::of(&status).tooltip;

    // Assert
    assert!(tooltip.encode_utf16().count() <= 127, "{tooltip}");
    assert!(tooltip.ends_with('…'), "{tooltip}");
}

#[test]
fn without_a_sign_in_or_folders_there_is_nothing_to_pause() {
    // Arrange
    let mut status = status(Vec::new());
    status.account = None;

    // Act
    let menu = View::of(&status).menu;

    // Assert
    assert_eq!(
        texts(&menu),
        [
            "Not signed in",
            "Pause sync",
            "Open settings",
            "Quit sunnycloud"
        ]
    );
    assert!(menu.iter().any(|item| matches!(
        item,
        Item::Choice {
            command: Command::Pause,
            is_enabled: false,
            ..
        }
    )));
}

#[test]
fn a_chosen_item_is_found_again_by_its_id() {
    for command in [
        Command::Pause,
        Command::Resume,
        Command::OpenSettings,
        Command::OpenFolder("/home/u/quit".to_owned()),
        Command::Quit,
    ] {
        assert_eq!(Command::parse(&command.id()), Some(command));
    }
    assert_eq!(Command::parse("12"), None);
}

#[tokio::test]
async fn the_menu_pauses_and_resumes_through_the_daemon_and_ends_it() {
    // Arrange
    let daemon = FakeDaemon::new();
    let tray = tray(&daemon);
    let screen = Screen::default();
    let shown = screen.clone();
    let (chosen, choices) = std::sync::mpsc::channel();
    let start = move |first, events| {
        shown.show(first);
        chosen.send(events).expect("events");
        Ok(Box::new(shown) as Box<dyn Show>)
    };
    let opened = Mutex::new(Vec::new());
    let open = |command: &Command| {
        opened.lock().expect("opened").push(command.clone());
        Err(io::Error::other("no such program"))
    };

    let user = async {
        screen.wait_for("Pause sync").await;
        let events: UnboundedSender<Event> = choices.recv().expect("events");
        let choose = |command| events.send(Event::Chosen(command)).expect("the tray runs");

        // Act
        choose(Command::OpenSettings);
        choose(Command::Pause);
        screen.wait_for("Resume sync").await;
        let paused = daemon.status().await.expect("status").pairs[0].state;
        choose(Command::Resume);
        screen.wait_for("Pause sync").await;
        choose(Command::Quit);
        paused
    };
    let (ended, paused) = tokio::join!(tray.run_with(start, open), user);

    // Assert
    assert_eq!(ended, Ended::Quit);
    assert_eq!(paused, PairState::Paused);
    let state = daemon.status().await.expect("status").pairs[0].state;
    assert_eq!(state, PairState::Active);
    assert_eq!(*opened.lock().expect("opened"), [Command::OpenSettings]);
}

#[tokio::test]
async fn without_a_tray_the_daemon_still_answers() {
    // Arrange
    let daemon = FakeDaemon::new();
    let opens = |_: &Command| Ok(());

    // Act
    let at_start = tray(&daemon)
        .run_with(|_, _| Err(io::Error::other("no bus")), opens)
        .await;
    let later = tray(&daemon)
        .run_with(
            |_, events: UnboundedSender<Event>| {
                let _open = events.send(Event::Failed("the bus is gone".to_owned()));
                Ok(Box::new(Screen::default()) as Box<dyn Show>)
            },
            opens,
        )
        .await;

    // Assert
    assert_eq!([at_start, later], [Ended::NoTray, Ended::NoTray]);
    assert!(daemon.status().await.is_ok());
}

#[test]
fn the_logo_is_a_full_picture_with_clear_corners() {
    let picture = picture::logo();

    assert_eq!(picture.len(), (picture::SIDE * picture::SIDE * 4) as usize);
    assert_eq!(picture[3], 0);
}
