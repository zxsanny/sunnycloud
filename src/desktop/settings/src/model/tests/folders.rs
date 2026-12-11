use ipc_schema::{FolderEntry, FolderPage, PageToken, PairTarget};

use super::*;
use crate::model::folders::Msg;

fn folder(number: u8) -> FolderEntry {
    FolderEntry {
        node_id: node(number),
        name: format!("folder{number}"),
    }
}

fn page(numbers: &[u8], next: Option<&str>) -> Answer<FolderPage> {
    Ok(FolderPage {
        items: numbers.iter().copied().map(folder).collect(),
        next: next.map(|token| PageToken(token.to_owned())),
    })
}

fn act(model: &mut Model, msg: Msg) -> Vec<Effect> {
    model.update(super::Msg::Folders(msg))
}

/// The ticket, the folder and the page of a question for server folders.
fn question(effects: &[Effect]) -> (Ticket, Option<NodeId>, Option<PageToken>) {
    let [Effect::ListFolders(ticket, parent, page)] = effects else {
        panic!("no question for folders: {effects:?}");
    };
    (*ticket, parent.clone(), page.clone())
}

/// The open form with a local folder and two server folders to pick from.
fn form() -> Model {
    let mut model = window(signed_in());
    let (ticket, ..) = question(&act(&mut model, Msg::OpenForm));
    act(&mut model, Msg::Page(ticket, page(&[1, 2], None)));
    act(
        &mut model,
        Msg::LocalChosen(Some("/home/m/Music".to_owned())),
    );
    model
}

fn target(effects: &[Effect]) -> &PairTarget {
    let [Effect::AddPair(spec)] = effects else {
        panic!("no pair is added: {effects:?}");
    };
    assert_eq!(spec.local_root, "/home/m/Music");
    assert_eq!(spec.rules_text, "");
    &spec.target
}

#[test]
fn pause_resume_and_remove_are_one_call_each() {
    // Arrange
    let pairs = vec![
        pair(1, PairState::Active, ""),
        pair(2, PairState::Paused, ""),
    ];
    let mut model = window(DaemonStatus {
        pairs,
        ..signed_in()
    });

    // Act and assert
    assert_eq!(
        act(&mut model, Msg::Pause(PairId(1))),
        [Effect::PausePair(PairId(1))]
    );
    assert_eq!(
        act(&mut model, Msg::Remove(PairId(1))),
        [],
        "the first call is not answered yet"
    );
    assert_eq!(
        act(&mut model, Msg::Resume(PairId(2))),
        [Effect::ResumePair(PairId(2))]
    );
    act(&mut model, Msg::Changed(PairId(1), Ok(())));
    assert_eq!(
        act(&mut model, Msg::Remove(PairId(1))),
        [Effect::RemovePair(PairId(1))]
    );
}

#[test]
fn a_picked_folder_is_sent_by_its_id() {
    // Arrange
    let mut model = form();

    // Act
    act(&mut model, Msg::Pick(1));
    let calls = act(&mut model, Msg::Submit);

    // Assert
    assert_eq!(target(&calls), &PairTarget::NodeId { node_id: node(2) });
    assert!(
        act(&mut model, Msg::Submit).is_empty(),
        "one call per action"
    );
}

#[test]
fn a_typed_path_is_sent_as_typed() {
    // Arrange
    let mut model = form();

    // Act
    act(&mut model, Msg::TypePath("Photos/2026".to_owned()));
    let calls = act(&mut model, Msg::Submit);

    // Assert
    let typed = PairTarget::Path {
        server_path: "Photos/2026".to_owned(),
        create_if_missing: true,
    };
    assert_eq!(target(&calls), &typed);
}

#[test]
fn a_form_with_both_or_neither_target_or_no_local_folder_sends_nothing() {
    // Arrange
    let mut both = form();
    act(&mut both, Msg::Pick(0));
    act(&mut both, Msg::TypePath("Photos".to_owned()));
    let mut neither = form();
    act(&mut neither, Msg::TypePath("  ".to_owned()));
    let mut no_local = window(signed_in());
    act(&mut no_local, Msg::OpenForm);
    act(&mut no_local, Msg::TypePath("Photos".to_owned()));

    // Act and assert
    for model in [&mut both, &mut neither, &mut no_local] {
        assert!(act(model, Msg::Submit).is_empty());
    }
    assert!(
        both.folders
            .form
            .as_ref()
            .is_some_and(|form| form.has_two_targets())
    );
    act(&mut both, Msg::Pick(0));
    assert!(matches!(
        target(&act(&mut both, Msg::Submit)),
        PairTarget::Path { .. }
    ));
}

#[test]
fn every_error_of_a_new_pair_is_shown_at_its_control() {
    let cases = [
        (ControlError::RootInvalid, [true, false, false]),
        (ControlError::RootNested, [true, false, false]),
        (ControlError::CloudManagedRoot, [true, false, false]),
        (ControlError::AlreadyPaired, [false, true, false]),
        (ControlError::UnknownFolder, [false, true, false]),
        (ControlError::RulesInvalid { line: 1 }, [false, false, true]),
        (ControlError::NotSignedIn, [false, false, true]),
    ];
    for (error, places) in cases {
        // Arrange
        let mut model = form();
        act(&mut model, Msg::Pick(0));
        act(&mut model, Msg::Submit);
        let gone = error == ControlError::UnknownFolder;

        // Act
        act(&mut model, Msg::Added(refused(error.clone())));

        // Assert
        let form = model.folders.form.as_ref().expect("the form stays open");
        let shown = [&form.local_error, &form.server_error, &form.form_error];
        assert_eq!(shown.map(Option::is_some), places, "{error:?}");
        assert_eq!(form.picked.is_none(), gone, "{error:?}");
        assert_eq!(act(&mut model, Msg::Submit).is_empty(), gone, "{error:?}");
    }
}

#[test]
fn the_picker_goes_through_pages_and_folders() {
    // Arrange
    let mut model = window(signed_in());

    // Act
    let (first, parent, _) = question(&act(&mut model, Msg::OpenForm));
    assert_eq!(parent, None);
    act(&mut model, Msg::Page(first, page(&[1], Some("2"))));
    let (second, parent, token) = question(&act(&mut model, Msg::More));
    assert_eq!((parent, token), (None, Some(PageToken("2".to_owned()))));
    act(&mut model, Msg::Page(second, page(&[2], None)));
    let (nested, parent, token) = question(&act(&mut model, Msg::Enter(1)));

    // Assert
    assert_eq!((parent, token), (Some(node(2)), None));
    act(&mut model, Msg::Page(second, page(&[9], None)));
    act(&mut model, Msg::Page(nested, page(&[3], None)));
    let form = model.folders.form.as_ref().expect("a form");
    assert_eq!(
        form.folders.items,
        [folder(3)],
        "an answer about another folder is dropped"
    );
    let (_, parent, _) = question(&act(&mut model, Msg::Up));
    assert_eq!(parent, None);
}

#[test]
fn a_picked_folder_stays_picked_while_the_user_looks_into_others() {
    // Arrange
    let mut model = form();
    act(&mut model, Msg::Pick(0));

    // Act
    act(&mut model, Msg::Enter(1));

    // Assert
    assert_eq!(
        target(&act(&mut model, Msg::Submit)),
        &PairTarget::NodeId { node_id: node(1) }
    );
}

#[test]
fn a_system_without_a_folder_dialog_is_told_what_to_install() {
    // Arrange
    let mut model = form();

    // Act
    let calls = act(&mut model, Msg::ChooseLocal);
    let twice = act(&mut model, Msg::ChooseLocal);
    act(&mut model, Msg::NoDialog);

    // Assert
    assert_eq!(calls, [Effect::PickFolder]);
    assert!(twice.is_empty(), "one dialog at a time");
    let form = model.folders.form.as_ref().expect("a form");
    let error = form.local_error.as_ref().expect("a message");
    assert!(error.text.contains("portal") && error.text.contains("zenity"));
    act(&mut model, Msg::LocalChosen(None));
    let form = model.folders.form.as_ref().expect("a form");
    assert_eq!(
        form.local.as_deref(),
        Some("/home/m/Music"),
        "a cancelled dialog changes nothing"
    );
}
