//! The form of an encrypted name (AZ-4662).

use sc_names::{
    MAX_LONG_SEALED_NAME_BYTES, NameError, is_long_sealed_name, is_sealed_name, validate_name,
    validate_stored_name,
};

#[test]
fn only_216_or_1444_base64url_characters_alone_or_before_a_copy_suffix_have_the_form() {
    // Arrange
    let sealed = "Az09-_xy".repeat(27);
    let long = "Az09".repeat(361);
    let cases = [
        (sealed.clone(), true),
        (
            format!("{sealed} (conflict copy 2026-12-16 09-07 phone)"),
            true,
        ),
        (format!("{sealed} (2)"), true),
        ("Tax return 2026.pdf".to_owned(), false),
        (sealed[1..].to_owned(), false),
        (format!("{sealed}A"), false),
        (format!("{sealed}.pdf"), false),
        (format!("{} ", &sealed[1..]), false),
        (format!("é{}", &sealed[2..]), false),
        (format!("{}é", &sealed[1..]), false),
        (long.clone(), true),
        (format!("{long} (2)"), true),
        (long[1..].to_owned(), false),
        (format!("{long}A"), false),
        (format!("{long}.pdf"), false),
        (format!("é{}", &long[2..]), false),
        (String::new(), false),
    ];

    for (name, expected) in cases {
        // Act
        let seen = is_sealed_name(&name);

        // Assert
        assert_eq!(seen, expected, "{name}");
    }
}

#[test]
fn the_long_form_is_a_stored_name_only_and_has_room_for_one_suffix() {
    // Arrange
    let long = "Az09".repeat(361);
    let filled = |len: usize| format!("{long} ({}", "x".repeat(len - long.len() - 2));
    let most = MAX_LONG_SEALED_NAME_BYTES;
    let cases = [
        ("Tax return 2026.pdf".to_owned(), Ok(())),
        ("a".repeat(255), Ok(())),
        ("a".repeat(256), Err(NameError::TooLong(256))),
        (long.clone(), Ok(())),
        (filled(most), Ok(())),
        (filled(most + 1), Err(NameError::TooLong(most + 1))),
        (format!("{long}a"), Err(NameError::TooLong(1445))),
        (format!("{long} (a/b)"), Err(NameError::ContainsSlash)),
        (format!("{long} (\n)"), Err(NameError::ControlChar)),
    ];

    for (name, expected) in cases {
        // Act
        let stored = validate_stored_name(&name).map(|valid| assert_eq!(valid.as_str(), name));

        // Assert
        assert_eq!(stored, expected, "{} bytes", name.len());
        if is_long_sealed_name(&name) {
            assert!(
                validate_name(&name).is_err(),
                "never a name outside a vault"
            );
        }
    }
}
