//! The generators in CI mode (AC-6): an operation or ID parameter with no case fails both, and the matrix size is
//! the registry's.

use super::document::{Document, registry_routes};
use super::plans::{ANSWERED_AFTER_THE_UPGRADE, csrf_plan, idor_plan};
use super::samples::has_case_data;
use super::world::PER_ACCOUNT_FAKES;

fn per_account(owner: &str) -> bool {
    PER_ACCOUNT_FAKES.contains(&owner)
}

#[test]
fn the_release_registry_has_a_case_for_every_operation_and_every_id_parameter() {
    // Arrange
    let doc = Document::production();
    let pairs: usize = registry_routes()
        .iter()
        .filter(|def| !ANSWERED_AFTER_THE_UPGRADE.contains(&def.spec.owner))
        .map(|def| def.spec.params.iter().filter(|param| param.id).count())
        .sum();

    // Act
    let csrf = csrf_plan(&doc, &has_case_data);
    let idor = idor_plan(&doc, &per_account);

    // Assert
    assert!(csrf.is_ok(), "{:?}", csrf.err());
    let cases = idor.expect("no IDOR gaps");
    println!(
        "IDOR matrix: {} (operation, ID parameter) pairs",
        cases.len()
    );
    assert_eq!(cases.len(), pairs);
}
