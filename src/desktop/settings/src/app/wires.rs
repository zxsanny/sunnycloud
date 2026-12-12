//! What the user does on a screen becomes a message.

use ipc_schema::PairId;
use slint::{ComponentHandle, SharedString, Weak};

use super::{at_once, post, ui};
use crate::model::settings::Key;
use crate::model::status::Kind;
use crate::model::{Msg, account, attention, folders, rules, settings, status};

pub(super) fn connect(window: &ui::App) {
    window
        .global::<ui::Shell>()
        .on_start_daemon(|| post(Msg::StartDaemon));
    window
        .global::<ui::Shell>()
        .on_open_licences(|| post(Msg::OpenLicences));
    account(window);
    folders(window);
    rules(window);
    settings(window);
    status(window);
    attention(window);
}

fn account(window: &ui::App) {
    let page = window.global::<ui::Account>();
    let field = window.as_weak();
    page.on_apply(move || {
        read(&field, |window| {
            let address = window.global::<ui::Account>().get_address();
            Msg::Account(account::Msg::ApplyServer(address.trim().to_owned()))
        });
    });
    page.on_start(|| post(Msg::Account(account::Msg::SignIn)));
    page.on_sign_out(|| post(Msg::Account(account::Msg::SignOut)));
}

fn folders(window: &ui::App) {
    let send = |msg| post(Msg::Folders(msg));
    let page = window.global::<ui::Folders>();
    page.on_pause(move |id| of_pair(&id, |id| send(folders::Msg::Pause(id))));
    page.on_resume(move |id| of_pair(&id, |id| send(folders::Msg::Resume(id))));
    page.on_remove(move |id| of_pair(&id, |id| send(folders::Msg::Remove(id))));
    page.on_open_form(move || send(folders::Msg::OpenForm));
    page.on_close_form(move || send(folders::Msg::CloseForm));
    page.on_choose_local(move || send(folders::Msg::ChooseLocal));
    page.on_enter(move |place| at(place, |place| send(folders::Msg::Enter(place))));
    page.on_up(move || send(folders::Msg::Up));
    page.on_pick(move |place| at(place, |place| send(folders::Msg::Pick(place))));
    page.on_load_more(move || send(folders::Msg::More));
    page.on_type_path(|path| at_once(Msg::Folders(folders::Msg::TypePath(path.into()))));
    page.on_add(move || send(folders::Msg::Submit));
}

fn rules(window: &ui::App) {
    let page = window.global::<ui::Rules>();
    page.on_select(|place| at(place, |place| post(Msg::Rules(rules::Msg::Select(place)))));
    page.on_edited(|text| at_once(Msg::Rules(rules::Msg::Edited(text.into()))));
    page.on_save(|| post(Msg::Rules(rules::Msg::Save)));
}

fn settings(window: &ui::App) {
    let page = window.global::<ui::Settings>();
    let field = window.as_weak();
    page.on_apply_bandwidth(move || {
        read(&field, |window| {
            let text = window.global::<ui::Settings>().get_bandwidth();
            Msg::Settings(settings::Msg::ApplyBandwidth(text.into()))
        });
    });
    let toggle = |key, on| post(Msg::Settings(settings::Msg::Toggle(key, on)));
    page.on_set_throttle(move |on| toggle(Key::Throttle, on));
    page.on_set_autostart(move |on| toggle(Key::Autostart, on));
    page.on_set_tray(move |on| toggle(Key::Tray, on));
}

fn status(window: &ui::App) {
    let send = |msg| post(Msg::Lists(msg));
    let page = window.global::<ui::Status>();
    page.on_opened(move || send(status::Msg::Opened));
    page.on_closed(move || send(status::Msg::Closed));
    page.on_more_skipped(move || send(status::Msg::More(Kind::Skipped)));
    page.on_more_escaped(move || send(status::Msg::More(Kind::Escaped)));
    page.on_more_problems(move || send(status::Msg::More(Kind::Problems)));
}

fn attention(window: &ui::App) {
    let send = |msg| post(Msg::Attention(msg));
    let page = window.global::<ui::Attention>();
    page.on_restore(move |id| of_pair(&id, |id| send(attention::Msg::Restore(id))));
    page.on_delete(move |id| of_pair(&id, |id| send(attention::Msg::Delete(id))));
    page.on_confirm(move || send(attention::Msg::Confirm));
    page.on_decline(move || send(attention::Msg::Decline));
}

/// Sends what a field of the window holds now.
fn read(window: &Weak<ui::App>, message: impl FnOnce(&ui::App) -> Msg) {
    if let Some(window) = window.upgrade() {
        post(message(&window));
    }
}

/// The screens hold the number of a pair as text, because their own numbers are smaller.
fn of_pair(id: &SharedString, act: impl FnOnce(PairId)) {
    match id.parse() {
        Ok(id) => act(PairId(id)),
        Err(error) => tracing::error!(%error, "a button without a pair"),
    }
}

fn at(place: i32, act: impl FnOnce(usize)) {
    if let Ok(place) = usize::try_from(place) {
        act(place);
    }
}
