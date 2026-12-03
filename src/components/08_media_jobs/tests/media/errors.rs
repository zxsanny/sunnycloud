//! AC-6: each 08 error converts to its wire code and status, and every code has exactly one status in the
//! shared table.

use media_api::MediaError;
use sc_error::{BusinessError, DomainError, ErrorCode};

const CASES: [(MediaError, &str, u16); 8] = [
    (MediaError::LeaseLost, "lease_lost", 409),
    (MediaError::RevisionObsolete, "revision_obsolete", 404),
    (MediaError::NotReady, "thumbnail_not_ready", 404),
    (MediaError::NotFound, "thumbnail_unavailable", 404),
    (MediaError::Forbidden, "forbidden", 403),
    (MediaError::OutputTooLarge, "output_too_large", 413),
    (MediaError::OutputTypeRejected, "output_type_rejected", 422),
    (MediaError::OutputKindRejected, "output_kind_rejected", 422),
];

/// Every error has its code and status, converts to a business value with no parameters, appears once in the
/// shared table with one status, and the eight errors use eight different codes.
#[test]
fn every_error_has_its_code_status_conversion_and_one_entry_in_the_shared_table() {
    let mut wires = Vec::new();
    for (error, wire, status) in CASES {
        // Arrange
        let expected = ErrorCode::from_wire(wire).expect("code in the table");

        // Act
        let code = error.code();
        let business = BusinessError::from(error);
        let domain = DomainError::from(error);
        let found: Vec<&ErrorCode> = ErrorCode::ALL
            .iter()
            .filter(|code| code.as_str() == wire)
            .collect();

        // Assert
        assert_eq!(
            (code.as_str(), code.status()),
            (wire, status),
            "{error:?}: its code and status"
        );
        assert_eq!(business.code, expected, "{error:?}: the business code");
        assert_eq!(
            business.params,
            Default::default(),
            "{error:?}: no parameters"
        );
        assert!(
            matches!(domain, DomainError::Business(inner) if inner == business),
            "{error:?}: the domain error wraps the business value"
        );
        assert_eq!(found.len(), 1, "{wire}: once in the shared table");
        assert_eq!(found[0].status(), status, "{wire}: the table status");
        wires.push(code.as_str());
    }

    // Act
    wires.sort_unstable();
    wires.dedup();

    // Assert
    assert_eq!(wires.len(), CASES.len(), "the eight errors use eight codes");
}
