//! The form of an encrypted name (AZ-4662).

use sc_names::is_sealed_name;

#[test]
fn only_216_base64url_characters_alone_or_before_a_copy_suffix_have_the_form() {
    // Arrange
    let sealed = "Az09-_xy".repeat(27);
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
        (String::new(), false),
    ];

    for (name, expected) in cases {
        // Act
        let seen = is_sealed_name(&name);

        // Assert
        assert_eq!(seen, expected, "{name}");
    }
}
