use ipc_schema::{ACCESS_DENIED, DaemonStatus, PairId, PairState, PairView};

const NAME: &str = "sunnycloud";
/// Windows cuts a tooltip after 127 UTF-16 units.
const TOOLTIP_MAX: usize = 127;

/// What the user can choose in the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Pause,
    Resume,
    OpenSettings,
    OpenFolder(String),
    Quit,
}

const FOLDER: &str = "folder:";

impl Command {
    /// The menu hands this back when the item is chosen. An old menu that is still open stays right.
    pub(super) fn id(&self) -> String {
        match self {
            Self::Pause => "pause".to_owned(),
            Self::Resume => "resume".to_owned(),
            Self::OpenSettings => "settings".to_owned(),
            Self::OpenFolder(path) => format!("{FOLDER}{path}"),
            Self::Quit => "quit".to_owned(),
        }
    }

    pub(super) fn parse(id: &str) -> Option<Self> {
        Some(match id {
            "pause" => Self::Pause,
            "resume" => Self::Resume,
            "settings" => Self::OpenSettings,
            "quit" => Self::Quit,
            id => Self::OpenFolder(id.strip_prefix(FOLDER)?.to_owned()),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// Only to be read.
    Text(String),
    Separator,
    Choice {
        text: String,
        command: Command,
        is_enabled: bool,
    },
    /// A menu of its own.
    More {
        text: String,
        items: Vec<Item>,
    },
}

/// Everything the icon shows of a status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub tooltip: String,
    pub menu: Vec<Item>,
}

impl View {
    pub fn of(status: &DaemonStatus) -> Self {
        let state = state(status);
        let has_pairs = !status.pairs.is_empty();
        let toggle = if has_pairs && status.pairs.iter().all(is_paused) {
            choice("Resume sync", Command::Resume, true)
        } else {
            choice("Pause sync", Command::Pause, has_pairs)
        };
        let folders = status.pairs.iter().map(|pair| {
            let open = Command::OpenFolder(pair.local_root.clone());
            choice(label(pair), open, true)
        });
        let mut menu = vec![Item::Text(state.clone())];
        let refused = status
            .pairs
            .iter()
            .filter(|pair| status.access_denied.contains(&pair.pair_id));
        menu.extend(refused.map(|pair| Item::Text(format!("{}: {ACCESS_DENIED}", label(pair)))));
        menu.extend([
            Item::Separator,
            toggle,
            choice("Open settings", Command::OpenSettings, true),
        ]);
        if has_pairs {
            menu.push(Item::More {
                text: "Open folder".to_owned(),
                items: folders.collect(),
            });
        }
        let holds = status.holds_to_show().count();
        if holds > 0 {
            let text = format!("Pending holds ({holds})…");
            menu.push(choice(&text, Command::OpenSettings, true));
        }
        menu.extend([
            Item::Separator,
            choice("Quit sunnycloud", Command::Quit, true),
        ]);
        Self {
            tooltip: tooltip(status, &state),
            menu,
        }
    }
}

fn state(status: &DaemonStatus) -> String {
    if status.account.is_none() {
        return "Not signed in".to_owned();
    }
    let state = if status.pairs.is_empty() {
        "No folders yet"
    } else if status.pairs.iter().all(is_paused) {
        "Paused"
    } else {
        "Syncing"
    };
    match status.holds_to_show().count() {
        0 => state.to_owned(),
        holds => format!("{state} · {holds} waiting for you"),
    }
}

fn tooltip(status: &DaemonStatus, state: &str) -> String {
    let mut text = format!("{NAME} · {state}");
    let mut note = |pairs: &[PairId], note: &str| {
        for pair in status.pairs.iter().filter(|p| pairs.contains(&p.pair_id)) {
            text.push_str(&format!(" · {}: {note}", label(pair)));
        }
    };
    note(&status.access_denied, "no access");
    note(&status.watcher_degraded, "rescan only");
    cut(&text)
}

fn cut(text: &str) -> String {
    if text.encode_utf16().count() <= TOOLTIP_MAX {
        return text.to_owned();
    }
    let mut units = 0;
    let mut cut: String = text
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units < TOOLTIP_MAX
        })
        .collect();
    cut.push('…');
    cut
}

fn choice(text: &str, command: Command, is_enabled: bool) -> Item {
    Item::Choice {
        text: text.to_owned(),
        command,
        is_enabled,
    }
}

fn is_paused(pair: &PairView) -> bool {
    pair.state == PairState::Paused
}

/// The name of the pair's folder; a disk root has none.
fn label(pair: &PairView) -> &str {
    let root = pair.local_root.trim_end_matches(['/', '\\']);
    let name = root.rsplit(['/', '\\']).next().unwrap_or_default();
    if name.is_empty() {
        &pair.local_root
    } else {
        name
    }
}
