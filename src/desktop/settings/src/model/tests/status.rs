use ipc_schema::{SkipReason, SkippedEntry, SkippedPage};

use super::*;
use crate::model::status::{Kind, Msg, headline};

fn act(model: &mut Model, msg: Msg) -> Vec<Effect> {
    model.update(super::Msg::Lists(msg))
}

fn skipped(count: u64) -> DaemonStatus {
    DaemonStatus {
        skipped_count: count,
        ..signed_in()
    }
}

#[test]
fn the_lists_are_read_when_the_tab_is_opened_and_again_when_their_count_changes() {
    // Arrange
    let mut model = window(skipped(1));

    // Act and assert
    let closed = model.update(super::Msg::Status(Ok(skipped(2))));
    assert!(closed.is_empty(), "nobody looks at the lists");
    assert_eq!(act(&mut model, Msg::Opened).len(), 3);
    let same = model.update(super::Msg::Status(Ok(skipped(2))));
    assert!(same.is_empty());
    let more = model.update(super::Msg::Status(Ok(skipped(3))));
    assert!(
        matches!(more[..], [Effect::ListSkipped(_, None)]),
        "{more:?}"
    );
    act(&mut model, Msg::Closed);
    let closed = model.update(super::Msg::Status(Ok(skipped(4))));
    assert!(closed.is_empty());
}

#[test]
fn a_list_goes_on_where_its_last_page_ended() {
    // Arrange
    let mut model = window(skipped(2));
    let opened = act(&mut model, Msg::Opened);
    let Effect::ListSkipped(ticket, None) = opened[0] else {
        panic!("no question: {opened:?}");
    };
    let token = ipc_schema::PageToken("2".to_owned());
    let page = SkippedPage {
        items: vec![SkippedEntry {
            pair_id: PairId(1),
            rel_path: "a".to_owned(),
            reason: SkipReason::Symlink,
        }],
        next: Some(token.clone()),
    };

    // Act
    act(&mut model, Msg::Skipped(ticket, Ok(page)));
    let more = act(&mut model, Msg::More(Kind::Skipped));

    // Assert
    assert_eq!(more, [Effect::ListSkipped(ticket + 1, Some(token))]);
}

#[test]
fn the_headline_names_what_the_user_has_to_know_first() {
    let with = |states: &[PairState]| {
        let states = states.iter().copied().zip(1..);
        DaemonStatus {
            pairs: states.map(|(state, id)| pair(id, state, "")).collect(),
            ..signed_in()
        }
    };
    let title = |status: &DaemonStatus| headline(status, true).0;

    assert_eq!(
        headline(&with(&[PairState::Active]), false).0,
        "Not signed in"
    );
    assert_eq!(title(&signed_in()), "Nothing to sync yet");
    assert_eq!(title(&with(&[PairState::Paused])), "Paused");
    assert_eq!(
        title(&with(&[PairState::Paused, PairState::RootMissing])),
        "Waiting for you"
    );
    let mixed = with(&[
        PairState::Active,
        PairState::Paused,
        PairState::HoldMassDelete,
        PairState::RootMissing,
    ]);
    let (title, text) = headline(&mixed, true);
    assert_eq!(title, "Sync is on");
    assert_eq!(text, "1 pair active, 1 paused, 2 waiting for you.");
}
