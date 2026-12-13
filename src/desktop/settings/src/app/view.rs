//! Puts the model on the screens. A property that gets the value it has does not change anything, and lists are
//! changed row by row, so the focus and the scroll position stay where the user left them.

use std::collections::HashMap;
use std::rc::Rc;

use ipc_schema::{DaemonStatus, HoldKind, PairState, PairView};
use slint::{ComponentHandle, Model as _, ModelRc, SharedString, VecModel};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::ui;
use crate::model::account::Login;
use crate::model::attention::{self, ACCESS_DENIED, hold_text};
use crate::model::list::Paged;
use crate::model::settings::{Key, SettingsTab};
use crate::model::{Link, Model, folders, status};
use crate::text::{self, counted, entry_path, visible};

/// What a screen can change by itself, as it was set last.
#[derive(Default)]
pub(super) struct Shown {
    server: Option<String>,
    settings: HashMap<Key, Option<u64>>,
    /// The first status decided which tab is in front.
    begun: bool,
}

pub(super) fn about(window: &ui::App) {
    let version = env!("CARGO_PKG_VERSION");
    window.global::<ui::Shell>().set_version(version.into());
}

impl Shown {
    pub(super) fn show(&mut self, window: &ui::App, model: &Model) {
        let shell = window.global::<ui::Shell>();
        shell.set_link(match &model.link {
            Link::Connecting => ui::Link::Connecting,
            Link::Connected => ui::Link::Connected,
            Link::NotRunning => ui::Link::NotRunning,
            Link::Refused(_) => ui::Link::Refused,
        });
        if let Link::Refused(why) = &model.link {
            shell.set_refused(shown(Some(why)));
        }
        shell.set_start_failed(model.start_failed);
        shell.set_licences_failed(model.licences_failed);

        self.account(window, model);
        self.settings(window, &model.settings);
        let Some(status) = &model.status else { return };
        if !std::mem::replace(&mut self.begun, true) && status.account.is_none() {
            // Nothing else works before the sign-in.
            window.set_start_tab(0);
        }
        show_folders(window, model, status);
        show_rules(window, model, status);
        show_status(window, model, status);
        show_attention(window, model, status);
    }

    fn account(&mut self, window: &ui::App, model: &Model) {
        let account = &model.account;
        let page = window.global::<ui::Account>();
        if model.status.is_some() && self.server != account.server {
            self.server.clone_from(&account.server);
            page.set_address(account.server.as_deref().unwrap_or_default().into());
        }
        page.set_server(visible(account.server.as_deref().unwrap_or_default()).into());
        page.set_server_error(shown(account.server_error.as_ref()));
        page.set_applied(account.applied);
        page.set_applying(account.applying);
        page.set_login_error(shown(account.login_error.as_ref()));
        page.set_signing_out(account.signing_out);
        page.set_not_revoked(account.not_revoked);
        page.set_sign_in(match &account.login {
            _ if account.is_signed_in() => ui::SignIn::SignedIn,
            Login::SignedOut | Login::Approved => ui::SignIn::SignedOut,
            Login::Starting => ui::SignIn::Starting,
            Login::Waiting(_) => ui::SignIn::Waiting,
            Login::Denied => ui::SignIn::Denied,
            Login::Expired => ui::SignIn::Expired,
        });
        let prompt = match &account.login {
            Login::Waiting(Some(prompt)) => Some(prompt),
            _ => None,
        };
        let part = |text: Option<&String>| visible(text.map_or("", String::as_str)).into();
        page.set_sign_in_address(part(prompt.map(|prompt| &prompt.verification_url)));
        page.set_code(part(prompt.map(|prompt| &prompt.user_code)));
        let expires =
            prompt.and_then(|prompt| expiry(&prompt.expires_at, OffsetDateTime::now_utc()));
        page.set_expires(expires.unwrap_or_default().into());
    }

    fn settings(&mut self, window: &ui::App, settings: &SettingsTab) {
        let page = window.global::<ui::Settings>();
        if let Some(values) = &settings.values {
            page.set_known(true);
            let mut stale = |key| {
                let revision = settings.revisions.get(&key).copied();
                self.settings.insert(key, revision) != Some(revision)
            };
            if stale(Key::Bandwidth) {
                page.set_bandwidth(values.bandwidth_limit.to_string().into());
            }
            if stale(Key::Throttle) {
                page.set_throttle(SettingsTab::throttled(values));
            }
            if stale(Key::Autostart) {
                page.set_autostart(values.autostart);
            }
            if stale(Key::Tray) {
                page.set_tray(values.tray);
            }
        }
        let applied = |key| settings.applied.get(&key).copied().unwrap_or_default();
        let error = |key| shown(settings.errors.get(&key));
        page.set_bandwidth_applied(applied(Key::Bandwidth));
        page.set_throttle_applied(applied(Key::Throttle));
        page.set_autostart_applied(applied(Key::Autostart));
        page.set_tray_applied(applied(Key::Tray));
        page.set_bandwidth_error(error(Key::Bandwidth));
        page.set_throttle_error(error(Key::Throttle));
        page.set_autostart_error(error(Key::Autostart));
        page.set_tray_error(error(Key::Tray));
    }
}

/// How long a code can still be used.
fn expiry(expires_at: &str, now: OffsetDateTime) -> Option<String> {
    let left = OffsetDateTime::parse(expires_at, &Rfc3339).ok()? - now;
    let minutes = u64::try_from(left.whole_seconds().max(0))
        .ok()?
        .div_ceil(60);
    Some(match minutes {
        0 => "The code has expired.".to_owned(),
        _ => format!(
            "The code expires in {}.",
            counted(minutes, "minute", "minutes")
        ),
    })
}

fn show_folders(window: &ui::App, model: &Model, status: &DaemonStatus) {
    let page = window.global::<ui::Folders>();
    let rows = status
        .pairs
        .iter()
        .map(|pair| pair_row(pair, model, status));
    set_rows(page.get_pairs(), rows, |rows| page.set_pairs(rows));
    page.set_error(shown(model.folders.error.as_ref()));
    page.set_form_open(model.folders.form.is_some());
    if let Some(form) = &model.folders.form {
        show_form(&page, form);
    }
}

fn pair_row(pair: &PairView, model: &Model, status: &DaemonStatus) -> ui::PairRow {
    let (state, mood) = match pair.state {
        _ if status.access_denied.contains(&pair.pair_id) => ("Access denied", ui::Mood::Danger),
        PairState::Active => ("Active", ui::Mood::Good),
        PairState::Paused => ("Paused", ui::Mood::Warning),
        PairState::HoldMassDelete => ("Deletes on hold", ui::Mood::Warning),
        PairState::RootMissing => ("Folder missing", ui::Mood::Danger),
    };
    let hold = status
        .holds
        .iter()
        .find(|hold| hold.pair_id == pair.pair_id && hold.kind == HoldKind::MassDelete);
    let hint = hold.map(|hold| {
        let files = u64::from(hold.local_deletes) + u64::from(hold.remote_deletes);
        format!(
            "{} in Attention",
            counted(files, "deletion waits", "deletions wait")
        )
    });
    ui::PairRow {
        id: pair.pair_id.0.to_string().into(),
        local: visible(&pair.local_root).into(),
        server: format!("Server folder {}", pair.server_node_id.as_str()).into(),
        state: state.into(),
        mood,
        hint: hint.unwrap_or_default().into(),
        rescan_only: status.watcher_degraded.contains(&pair.pair_id),
        paused: pair.state == PairState::Paused,
        busy: model.folders.busy.contains(&pair.pair_id),
    }
}

fn show_form(page: &ui::Folders, form: &folders::Form) {
    page.set_local(visible(form.local.as_deref().unwrap_or_default()).into());
    page.set_choosing(form.choosing);
    page.set_local_error(shown(form.local_error.as_ref()));
    let names = form.trail.iter().map(|folder| visible(&folder.name));
    let trail: Vec<String> = ["My files".to_owned()].into_iter().chain(names).collect();
    page.set_trail(trail.join(" / ").into());
    page.set_nested(!form.trail.is_empty());
    let rows = form.folders.items.iter().map(|folder| ui::FolderRow {
        name: visible(&folder.name).into(),
        picked: form.picked.as_ref() == Some(folder),
    });
    set_rows(page.get_folders(), rows, |rows| page.set_folders(rows));
    let picked = form.picked.as_ref().map(|folder| visible(&folder.name));
    page.set_picked(picked.unwrap_or_default().into());
    page.set_more(form.folders.has_more());
    page.set_loading(form.folders.loading);
    page.set_list_error(shown(form.folders.error.as_ref()));
    if page.get_typed() != form.typed.as_str() {
        page.set_typed(form.typed.as_str().into());
    }
    page.set_server_error(shown(form.server_error.as_ref()));
    page.set_form_error(shown(form.form_error.as_ref()));
    page.set_two_targets(form.has_two_targets());
    page.set_ready(form.spec().is_some());
    page.set_adding(form.adding);
}

fn show_rules(window: &ui::App, model: &Model, status: &DaemonStatus) {
    let page = window.global::<ui::Rules>();
    let names = status
        .pairs
        .iter()
        .map(|pair| SharedString::from(visible(&pair.local_root)));
    set_rows(page.get_pairs(), names, |rows| page.set_pairs(rows));
    let mut pairs = status.pairs.iter();
    let selected = pairs.position(|pair| Some(pair.pair_id) == model.rules.selected);
    page.set_selected(selected.map_or(-1, number));
    let draft = model.rules.draft().cloned().unwrap_or_default();
    if page.get_text() != draft.text.as_str() {
        page.set_text(draft.text.as_str().into());
    }
    let lines = number(draft.text.split('\n').count());
    if page.get_line_count() != lines {
        let numbers: Vec<String> = (1..=lines).map(|line| line.to_string()).collect();
        page.set_line_numbers(numbers.join("\n").into());
        page.set_line_count(lines);
    }
    page.set_marked(draft.marked.map_or(0, number));
    page.set_error(shown(draft.error.as_ref()));
    page.set_can_save(draft.can_save());
    page.set_saving(draft.saving());
    page.set_applied(model.rules.applied);
}

fn show_status(window: &ui::App, model: &Model, status: &DaemonStatus) {
    let page = window.global::<ui::Status>();
    let (title, sentence) = status::headline(status, model.account.is_signed_in());
    page.set_title(title.into());
    page.set_text(sentence.into());
    let update = status.update_available.as_ref();
    page.set_update(
        update
            .map_or_else(String::new, |update| visible(&update.version))
            .into(),
    );

    let rescanned = status.pairs.iter();
    let rescanned = rescanned.filter(|pair| status.watcher_degraded.contains(&pair.pair_id));
    let sentences = rescanned.map(|pair| {
        let folder = visible(&pair.local_root);
        let text =
            "can't be watched for changes, so sunnycloud looks through it from time to time.";
        SharedString::from(format!("{folder}: rescan only. This folder {text}"))
    });
    set_rows(page.get_rescan_only(), sentences, |rows| {
        page.set_rescan_only(rows)
    });

    let refused = status.pairs.iter();
    let refused = refused.filter(|pair| status.access_denied.contains(&pair.pair_id));
    let sentences = refused.map(|pair| {
        let folder = visible(&pair.local_root);
        SharedString::from(format!("{folder}: {ACCESS_DENIED}"))
    });
    set_rows(page.get_access_denied(), sentences, |rows| {
        page.set_access_denied(rows)
    });

    let lists = &model.lists;
    let path = |pair_id, rel_path: &str| entry_path(&status.pairs, pair_id, rel_path).into();
    page.set_skipped(listing(status.skipped_count, &lists.skipped));
    let entries = lists.skipped.items.iter().map(|entry| ui::Entry {
        path: path(entry.pair_id, &entry.rel_path),
        about: status::skip_reason(entry.reason).into(),
    });
    set_rows(page.get_skipped_entries(), entries, |rows| {
        page.set_skipped_entries(rows)
    });
    page.set_escaped(listing(status.escaped_count, &lists.escaped));
    let entries = lists.escaped.items.iter().map(|entry| ui::Entry {
        path: visible(&entry.original_name).into(),
        about: format!(
            "Saved here as {}",
            path(entry.pair_id, &entry.rel_path) as SharedString
        )
        .into(),
    });
    set_rows(page.get_escaped_entries(), entries, |rows| {
        page.set_escaped_entries(rows)
    });
    page.set_problems(listing(status.problem_count, &lists.problems));
    let entries = lists.problems.items.iter().map(|entry| ui::Entry {
        path: path(entry.pair_id, &entry.rel_path),
        about: status::problem_reason(entry.reason).into(),
    });
    set_rows(page.get_problem_entries(), entries, |rows| {
        page.set_problem_entries(rows)
    });
}

fn listing<T>(count: u64, list: &Paged<T>) -> ui::Listing {
    ui::Listing {
        count: i32::try_from(count).unwrap_or(i32::MAX),
        more: list.has_more(),
        loading: list.loading,
        error: shown(list.error.as_ref()),
    }
}

fn show_attention(window: &ui::App, model: &Model, status: &DaemonStatus) {
    let page = window.global::<ui::Attention>();
    let asking = model.attention.asking.as_ref();
    let refused = status.pairs.iter();
    let refused = refused.filter(|pair| status.access_denied.contains(&pair.pair_id));
    let refused = refused.map(|pair| ui::HoldRow {
        id: pair.pair_id.0.to_string().into(),
        local: visible(&pair.local_root).into(),
        access_denied: true,
        text: ACCESS_DENIED.into(),
        ..ui::HoldRow::default()
    });
    let rows = attention::holds(status).map(|hold| {
        let pair = status.pairs.iter().find(|pair| pair.pair_id == hold.pair_id);
        let row = ui::HoldRow {
            id: hold.pair_id.0.to_string().into(),
            local: pair.map_or_else(String::new, |pair| visible(&pair.local_root)).into(),
            busy: model.attention.busy.contains(&hold.pair_id),
            ..ui::HoldRow::default()
        };
        if hold.kind == HoldKind::RootMissing {
            let text = "The folder is missing, not mounted or empty, while sunnycloud remembers files in it. \
                This often means that the drive is unplugged. Nothing is deleted on the server. Connect the drive \
                or put the folder back, then sync goes on.";
            return ui::HoldRow { root_missing: true, text: text.into(), ..row };
        }
        let text = hold_text(hold);
        let question = if asking == Some(hold) { text.question } else { String::new() };
        ui::HoldRow {
            text: text.explanation.into(),
            deleted_here: i32::try_from(hold.local_deletes).unwrap_or(i32::MAX),
            deleted_there: i32::try_from(hold.remote_deletes).unwrap_or(i32::MAX),
            restore: text.restore.into(),
            delete: text.delete.into(),
            question: question.into(),
            ..row
        }
    });
    let rows = refused.chain(rows);
    set_rows(page.get_holds(), rows, |rows| page.set_holds(rows));
    page.set_error(shown(model.attention.error.as_ref()));
}

fn shown(error: Option<&text::Shown>) -> ui::Shown {
    let error = error.cloned().unwrap_or_default();
    ui::Shown {
        text: error.text.into(),
        reference: error.reference.into(),
    }
}

fn number(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Makes `current` hold `rows`, and changes only what differs. `set` gets a new list the first time.
fn set_rows<T: Clone + PartialEq + 'static>(
    current: ModelRc<T>,
    rows: impl Iterator<Item = T>,
    set: impl FnOnce(ModelRc<T>),
) {
    let Some(list) = current.as_any().downcast_ref::<VecModel<T>>() else {
        set(Rc::new(rows.collect::<VecModel<T>>()).into());
        return;
    };
    let mut count = 0;
    for (place, row) in rows.enumerate() {
        match list.row_data(place) {
            Some(old) if old == row => {}
            Some(_) => list.set_row_data(place, row),
            None => list.push(row),
        }
        count = place + 1;
    }
    while list.row_count() > count {
        list.remove(list.row_count() - 1);
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn the_time_a_code_has_left_is_rounded_up_to_minutes() {
        let now = datetime!(2026-12-11 14:22:30 UTC);

        for (expires_at, says) in [
            (
                "2026-12-11T14:37:00Z",
                Some("The code expires in 15 minutes."),
            ),
            (
                "2026-12-11T14:23:00Z",
                Some("The code expires in 1 minute."),
            ),
            ("2026-12-11T14:22:00Z", Some("The code has expired.")),
            ("soon", None),
        ] {
            assert_eq!(expiry(expires_at, now).as_deref(), says, "{expires_at}");
        }
    }
}
