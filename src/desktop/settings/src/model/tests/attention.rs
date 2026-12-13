use ipc_schema::{HoldDecision, HoldKind, HoldView};

use super::*;
use crate::model::attention::{Msg, hold_text};

fn hold(id: i64, kind: HoldKind, local_deletes: u32) -> HoldView {
    HoldView {
        pair_id: PairId(id),
        kind,
        local_deletes,
        remote_deletes: 0,
    }
}

fn held(local_deletes: u32) -> DaemonStatus {
    DaemonStatus {
        holds: vec![
            hold(1, HoldKind::MassDelete, local_deletes),
            hold(2, HoldKind::RootMissing, 0),
        ],
        ..signed_in()
    }
}

fn act(model: &mut Model, msg: Msg) -> Vec<Effect> {
    model.update(super::Msg::Attention(msg))
}

#[test]
fn files_are_restored_at_once() {
    let mut model = window(held(200));

    let calls = act(&mut model, Msg::Restore(PairId(1)));

    let restore = Effect::ResolveHold(PairId(1), HoldDecision::RestoreFromServer);
    assert_eq!(calls, [restore]);
}

#[test]
fn a_hold_is_decided_once() {
    // Arrange
    let mut model = window(held(200));
    act(&mut model, Msg::Restore(PairId(1)));

    // Act
    let again = act(&mut model, Msg::Restore(PairId(1)));
    act(&mut model, Msg::Delete(PairId(1)));
    let other = act(&mut model, Msg::Confirm);

    // Assert
    assert!(again.is_empty());
    assert!(other.is_empty(), "the files are being restored");
}

#[test]
fn deletes_are_sent_only_after_the_second_question() {
    // Arrange
    let mut model = window(held(200));

    // Act and assert
    assert!(
        act(&mut model, Msg::Confirm).is_empty(),
        "nothing was asked"
    );
    assert!(act(&mut model, Msg::Delete(PairId(1))).is_empty());
    assert!(act(&mut model, Msg::Decline).is_empty());
    assert!(act(&mut model, Msg::Confirm).is_empty(), "it was declined");
    act(&mut model, Msg::Delete(PairId(1)));
    let calls = act(&mut model, Msg::Confirm);
    let delete = Effect::ResolveHold(PairId(1), HoldDecision::ConfirmDeletes);
    assert_eq!(calls, [delete]);
    assert!(
        act(&mut model, Msg::Confirm).is_empty(),
        "one answer is one call"
    );
}

#[test]
fn a_yes_to_other_numbers_deletes_nothing() {
    for newer in [held(350), signed_in()] {
        // Arrange
        let mut model = window(held(200));
        act(&mut model, Msg::Delete(PairId(1)));

        // Act
        model.update(super::Msg::Status(Ok(newer)));

        // Assert
        assert!(act(&mut model, Msg::Confirm).is_empty());
    }
}

#[test]
fn a_missing_folder_offers_no_deletes() {
    let mut model = window(held(200));

    act(&mut model, Msg::Delete(PairId(2)));

    assert_eq!(model.attention.asking, None);
    assert!(act(&mut model, Msg::Confirm).is_empty());
    assert!(act(&mut model, Msg::Restore(PairId(2))).is_empty());
}

#[test]
fn a_hold_that_is_gone_is_told_and_the_status_read_again() {
    // Arrange
    let mut model = window(held(200));
    act(&mut model, Msg::Restore(PairId(1)));

    // Act
    let next = act(
        &mut model,
        Msg::Decided(PairId(1), refused(ControlError::NoSuchHold)),
    );

    // Assert
    assert!(model.attention.error.is_some());
    assert_eq!(next, [Effect::Status]);
}

#[test]
fn the_words_say_on_which_side_files_would_be_deleted() {
    let text = |local_deletes, remote_deletes| {
        hold_text(&HoldView {
            local_deletes,
            remote_deletes,
            ..hold(1, HoldKind::MassDelete, 0)
        })
    };

    assert_eq!(text(238, 0).question, "Delete 238 files on the server too?");
    assert_eq!(text(238, 0).delete, "Delete on server too");
    assert_eq!(text(0, 1).question, "Delete 1 file on this computer too?");
    let both = "Delete 200 files on the server and 300 files on this computer too?";
    assert_eq!(text(200, 300).question, both);
}

#[test]
fn a_refused_folder_is_not_also_called_missing() {
    // Arrange: the daemon holds a refused pair as root missing too.
    let refused = DaemonStatus {
        access_denied: vec![PairId(2)],
        ..held(200)
    };

    // Act
    let shown: Vec<PairId> = refused.holds_to_show().map(|hold| hold.pair_id).collect();
    let after_the_grant: Vec<PairId> = held(200).holds_to_show().map(|hold| hold.pair_id).collect();

    // Assert
    assert_eq!(shown, [PairId(1)]);
    assert_eq!(after_the_grant, [PairId(1), PairId(2)]);
}
