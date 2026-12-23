use crate::delete_guard::SENTINEL_NAME;
use crate::local_changes::{Rules, RulesInvalid};
use crate::platform_fs::TEMP_PREFIX;

const TEXT: &str = "*.log\nbuild/\n/root-only.txt\n!keep.log\ndocs/**/draft?.md\n";

#[test]
fn the_gitignore_grammar_decides_what_is_excluded() {
    // Arrange
    let rules = Rules::parse(TEXT, false).expect("rules");

    for (path, expected) in [
        ("a.log", true),
        ("keep.log", false),
        ("build/x", true),
        ("src/build/x", true),
        ("root-only.txt", true),
        ("sub/root-only.txt", false),
        ("docs/a/b/draft1.md", true),
        ("docs/draft12.md", false),
        // A file named like the excluded folder, and a `!` rule below an excluded folder.
        ("build", false),
        ("build/keep.log", true),
        ("A.LOG", false),
    ] {
        // Act
        let excluded = rules.excludes(path, false);

        // Assert
        assert_eq!(excluded, expected, "{path}");
    }
    assert!(rules.excludes("build", true));
    let insensitive = Rules::parse(TEXT, true).expect("rules");
    assert!(insensitive.excludes("A.LOG", false));
}

#[test]
fn finder_settings_are_not_synced_unless_a_rule_brings_them_back() {
    // Arrange
    let none = Rules::parse("", false).expect("rules");
    let back = Rules::parse("!.DS_Store\n", false).expect("rules");

    // Act, Assert
    for path in [".DS_Store", "a/b/.DS_Store"] {
        assert!(none.excludes(path, false), "{path}");
        assert!(!back.excludes(path, false), "{path}");
    }
}

#[test]
fn scratch_files_are_excluded_by_default_and_the_daemons_own_files_always() {
    // Arrange
    let own = format!("sub/{TEMP_PREFIX}abc");
    let rules = Rules::parse("!*.tmp\n!.sunnycloud*\n", false).expect("rules");
    let none = Rules::parse("", false).expect("rules");

    // Act, Assert
    for path in ["~$a.docx", "d/.~lock.a.odt#", "a.tmp", ".a.txt.swp", &own] {
        assert!(none.excludes(path, false), "{path}");
    }
    assert!(!none.excludes("a.txt", false));
    assert!(
        !rules.excludes("a.tmp", false),
        "a user rule brings it back"
    );
    assert!(rules.excludes(&own, false));
    assert!(rules.excludes(SENTINEL_NAME, false));
}

#[test]
fn what_is_in_a_vault_is_never_synced() {
    // Arrange: the two forms of an encrypted name, and a rule that would bring them back.
    let rules = Rules::parse("!*\n", false).expect("rules");

    // Act, Assert
    for sealed in ["aZ-9".repeat(54), "aZ-9".repeat(361)] {
        assert!(rules.excludes(&format!("Vault/{sealed}"), false));
        assert!(rules.excludes(&format!("Vault/{sealed}/{sealed}"), true));
    }
    assert!(
        !rules.excludes("Vault", true),
        "the vault's own folder has a readable name"
    );
}

#[test]
fn the_first_bad_line_is_named() {
    // Act
    let parsed = Rules::parse("*.log\n# fine\na[\nb[\n", false);

    // Assert
    assert_eq!(parsed.expect_err("bad"), RulesInvalid { line: 3 });
}
