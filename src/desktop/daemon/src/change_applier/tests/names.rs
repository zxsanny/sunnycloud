use super::*;
use crate::delete_guard::HeldDeletes;

/// On a disk with the rules of Windows.
fn windows() -> Device {
    with(fixture_on(true))
}

impl Device {
    /// Saved name and the name on the server.
    fn escaped(&self) -> Vec<(String, String)> {
        let entries = self.fx.index.escaped_entries(self.fx.pair_id);
        let entries = entries.expect("entries").into_iter();
        entries
            .map(|e| (e.rel_path.clone(), e.server_name().to_owned()))
            .collect()
    }
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(saved, name): &(&str, &str)| ((*saved).to_owned(), (*name).to_owned());
    expected.iter().map(owned).collect()
}

#[tokio::test]
async fn names_this_disk_cannot_hold_are_escaped_and_listed_and_never_sent_back() {
    // Arrange
    let mut a = windows();
    let folder = a.fx.server.add_folder(ROOT, "what?");
    a.fx.server.add_file(folder, "notes <draft>.md", SMALL);
    a.fx.server.add_file(ROOT, "Q3: plan?.docx", LARGE);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    let expected = pairs(&[
        ("Q3%3A plan%3F.docx", "Q3: plan?.docx"),
        ("what%3F", "what?"),
        ("what%3F/notes %3Cdraft%3E.md", "notes <draft>.md"),
    ]);
    assert_eq!(a.escaped(), expected);
    a.assert_no_echo().await;
    assert_eq!(a.pull().await, 0);
    assert_eq!(a.escaped(), expected, "a second pass changes nothing");
}

#[tokio::test]
async fn an_escaped_name_never_takes_the_place_of_another_file() {
    // Arrange
    let mut a = windows();
    a.fx.fs.add_file("a%3Ab", b"mine");
    let (escaped, _) = a.fx.server.add_file(ROOT, "a:b", SMALL);

    // Act
    a.pull().await;
    let beside_mine = a.escaped();
    a.fx.fs.remove("a%3Ab");
    let (late, _) = a.fx.server.add_file(ROOT, "c:d", SMALL);
    a.pull().await;
    let (real, _) = a.fx.server.add_file(ROOT, "c%3Ad", LARGE);
    let waiting = a.pull().await;

    // Assert
    assert_eq!(beside_mine, pairs(&[("a%3Ab (2)", "a:b")]));
    assert_eq!(a.node_of("a%3Ab (2)"), Some(escaped));
    assert_eq!(waiting, 0);
    assert_eq!(a.node_of("c%3Ad"), Some(real), "the real name wins");
    assert_eq!(a.node_of("c%3Ad (2)"), Some(late));
    assert_eq!(a.fx.fs.read("c%3Ad").as_deref(), Some(LARGE));
    assert_eq!(a.fx.fs.read("c%3Ad (2)").as_deref(), Some(SMALL));
    a.assert_no_echo().await;
}

#[tokio::test]
async fn an_edit_and_a_move_keep_the_name_on_the_server_and_a_rename_gives_a_new_one() {
    // Arrange
    let mut a = windows();
    let (node, _) = a.fx.server.add_file(ROOT, "a:b", SMALL);
    a.fx.server.add_folder(ROOT, "d");
    a.pull().await;
    let name = |a: &Device| a.fx.server.node(node).expect("node").name;

    // Act
    a.fx.fs.edit_file("a%3Ab", LARGE, 5);
    a.fx.changes(&["a%3Ab"]).await;
    a.fx.assert_synced("a%3Ab");
    let edited = name(&a);
    a.fx.fs.rename("a%3Ab", "d/a%3Ab");
    a.fx.changes(&["a%3Ab", "d/a%3Ab"]).await;
    let moved = (name(&a), a.escaped());
    a.fx.fs.rename("d/a%3Ab", "d/plain");
    a.fx.changes(&["d/a%3Ab", "d/plain"]).await;

    // Assert
    assert_eq!(edited, "a:b");
    let expected = pairs(&[("d/a%3Ab", "a:b")]);
    assert_eq!(moved, ("a:b".to_owned(), expected));
    assert_eq!(a.node_of("d/plain"), Some(node));
    assert_eq!(name(&a), "plain");
    assert!(a.escaped().is_empty());
}

#[tokio::test]
async fn a_rename_on_the_server_between_a_name_and_its_escaped_form_is_remembered() {
    // Arrange
    let mut a = windows();
    let (node, _) = a.fx.server.add_file(ROOT, "a:b", SMALL);
    a.pull().await;

    // Act
    a.fx.server.relocate(node, ROOT, "a%3Ab");
    a.pull().await;
    let real = a.escaped();
    a.fx.server.relocate(node, ROOT, "A:b");
    a.pull().await;

    // Assert
    assert!(real.is_empty(), "{real:?}");
    assert_eq!(a.escaped(), pairs(&[("A%3Ab", "A:b")]));
}

#[tokio::test]
async fn names_no_honest_server_sends_are_left_out() {
    // Arrange
    let mut a = device();
    for name in ["..", "../x", "/etc/x", "d/../../x", "a\0b", "a\u{202E}b"] {
        a.fx.server.add_file(ROOT, name, SMALL);
    }
    let folder = a.fx.server.add_folder(ROOT, "../d");
    a.fx.server.add_file(folder, "in", SMALL);
    a.fx.server.add_file(ROOT, "good", SMALL);

    // Act
    let waiting = a.pull().await;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.paths(), ["good"]);
}

#[tokio::test]
async fn a_delete_taken_back_brings_the_name_of_the_server_back() {
    // Arrange
    let mut a = windows();
    let (node, _) = a.fx.server.add_file(ROOT, "a:b", SMALL);
    a.pull().await;
    a.fx.fs.remove("a%3Ab");
    a.set_state("a%3Ab", EntryState::DeleteHeld);
    let held = HeldDeletes {
        local: vec!["a%3Ab".to_owned()],
        remote: Vec::new(),
    };

    // Act
    a.applier.restore(held).await.expect("restored");
    let waiting = a.apply().await.waiting;

    // Assert
    assert_eq!(waiting, 0);
    assert_eq!(a.escaped(), pairs(&[("a%3Ab", "a:b")]));
    assert_eq!(a.node_of("a%3Ab"), Some(node));
    a.assert_no_echo().await;
}
