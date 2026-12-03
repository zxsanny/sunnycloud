//! AC-6: feed-page checker, fixtures v1..v6 and the valid page of IT-13-11.

use sync_core_proto::{
    ChangeItem, ChangePage, ChangeState, Cursor, NodeKind, PageRule, check_page,
};
use uuid::Uuid;

const CURSOR: Cursor = Cursor::new(1, 100);

fn node(n: u128) -> Uuid {
    Uuid::from_u128(0x0190_c5f0_0000_7000_8000_0000_0000_0000 + n)
}

fn item(seq: u64, n: u128) -> ChangeItem {
    ChangeItem {
        node_id: node(n),
        parent_id: None,
        kind: NodeKind::Folder,
        name: format!("n{n}"),
        state: ChangeState::Live,
        revision_id: None,
        size: None,
        content_hash: None,
        seq,
    }
}

fn page(items: Vec<ChangeItem>, next: Cursor) -> ChangePage {
    ChangePage {
        items,
        next_cursor: next,
        has_more: true,
    }
}

fn valid_items() -> Vec<ChangeItem> {
    (101..=150).map(|seq| item(seq, u128::from(seq))).collect()
}

#[test]
fn check_page_passes_the_valid_pages_and_names_the_rule_of_each_of_the_violations_v1_to_v6() {
    // Arrange
    let valid = page(valid_items(), Cursor::new(1, 150));
    let valid_before = valid.clone();
    let cases: Vec<(&str, ChangePage, Result<(), PageRule>)> = vec![
        ("valid page passes unchanged", valid.clone(), Ok(())),
        (
            "empty page with the same cursor passes",
            page(Vec::new(), CURSOR),
            Ok(()),
        ),
        (
            "many items sharing one seq ordered by node id pass",
            page(
                vec![item(101, 1), item(101, 2), item(101, 3)],
                Cursor::new(1, 101),
            ),
            Ok(()),
        ),
        (
            "v1 descending seq is p1",
            page(vec![item(103, 3), item(102, 2)], Cursor::new(1, 150)),
            Err(PageRule::P1),
        ),
        (
            "v1 equal seq in descending node order is p1",
            page(vec![item(101, 2), item(101, 1)], Cursor::new(1, 150)),
            Err(PageRule::P1),
        ),
        (
            "v2 item at the cursor is p2",
            page(vec![item(100, 1), item(101, 2)], Cursor::new(1, 150)),
            Err(PageRule::P2),
        ),
        (
            "v2 item below the cursor is p2",
            page(vec![item(99, 1)], Cursor::new(1, 150)),
            Err(PageRule::P2),
        ),
        (
            "v3 item past the next cursor is p3",
            page(vec![item(101, 1), item(151, 2)], Cursor::new(1, 150)),
            Err(PageRule::P3),
        ),
        (
            "v4 next cursor in another epoch is p4",
            page(valid_items(), Cursor::new(2, 150)),
            Err(PageRule::P4),
        ),
        (
            "v4 empty page, next cursor in epoch 0 is p4",
            page(Vec::new(), Cursor::new(0, 200)),
            Err(PageRule::P4),
        ),
        (
            "v5 next cursor before the cursor is p5",
            page(Vec::new(), Cursor::new(1, 90)),
            Err(PageRule::P5),
        ),
        (
            "v6 duplicate seq and node is p6",
            page(vec![item(101, 1), item(101, 1)], Cursor::new(1, 150)),
            Err(PageRule::P6),
        ),
    ];

    // Act
    let outcomes: Vec<Result<(), PageRule>> = cases
        .iter()
        .map(|(_, page, _)| check_page(CURSOR, page).map_err(|error| error.rule))
        .collect();

    // Assert
    for ((label, _, expected), outcome) in cases.iter().zip(&outcomes) {
        assert_eq!(outcome, expected, "case {label}");
    }
    assert_eq!(valid, valid_before, "case valid page passes unchanged");
}

#[test]
fn violation_names_the_rule_in_its_message() {
    let error = check_page(CURSOR, &page(Vec::new(), Cursor::new(1, 90))).expect_err("p5");

    assert!(error.to_string().contains("P5"), "{error}");
    assert!(!error.detail.is_empty());
}
