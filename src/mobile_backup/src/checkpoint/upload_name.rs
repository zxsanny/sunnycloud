//! The name an asset is uploaded under (17 §4, F-10): its display name, or `<stem> (<asset_id>)<ext>` when another
//! asset already holds that name. The extension rule and the length limit are those of `sc_names`.

use sc_names::{
    COLLISION_SUFFIX_CLOSE, COLLISION_SUFFIX_OPEN, MAX_EXTENSION_BYTES, MAX_NAME_BYTES,
};

/// `IMG_0001.jpg` and id 202 give `IMG_0001 (202).jpg`. The stem is cut on a character boundary so that the result
/// stays within the name limit; the extension is the text from the last dot, when that dot is not the first
/// character and the text is at most `MAX_EXTENSION_BYTES` long.
pub(super) fn with_asset_id(display_name: &str, asset_id: i64) -> String {
    with_suffix(display_name, &asset_id.to_string())
}

/// The names an edit of the file `name` may get, best first: `IMG_0001 (edited).jpg`, then `IMG_0001 (edited 2).jpg`
/// and so on. An edit of an edit counts on.
pub(super) fn edited(name: &str) -> impl Iterator<Item = String> {
    let (stem, extension) = split(name);
    let (base, done) = edit_of(stem).unwrap_or((stem, 0));
    let first = format!("{base}{extension}");
    (done.saturating_add(1)..).map(move |number| match number {
        1 => with_suffix(&first, EDITED),
        _ => with_suffix(&first, &format!("{EDITED} {number}")),
    })
}

const EDITED: &str = "edited";

/// `IMG_0001 (edited 2)` is edit 2 of `IMG_0001`.
fn edit_of(stem: &str) -> Option<(&str, u32)> {
    let (base, label) = stem
        .strip_suffix(COLLISION_SUFFIX_CLOSE)?
        .rsplit_once(COLLISION_SUFFIX_OPEN)?;
    match label.strip_prefix(EDITED)? {
        "" => Some((base, 1)),
        number => Some((base, number.strip_prefix(' ')?.parse().ok()?)),
    }
}

fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= MAX_EXTENSION_BYTES => name.split_at(dot),
        _ => (name, ""),
    }
}

fn with_suffix(name: &str, label: &str) -> String {
    let (stem, extension) = split(name);
    let suffix = format!("{COLLISION_SUFFIX_OPEN}{label}{COLLISION_SUFFIX_CLOSE}");
    let room = MAX_NAME_BYTES.saturating_sub(suffix.len() + extension.len());
    let cut = (0..=room.min(stem.len()))
        .rev()
        .find(|&at| stem.is_char_boundary(at))
        .unwrap_or(0);
    format!("{}{suffix}{extension}", &stem[..cut])
}

#[cfg(test)]
mod tests {
    use sc_names::validate_name;

    use super::{edited, with_asset_id};

    #[test]
    fn the_asset_id_goes_between_the_stem_and_the_extension() {
        // Arrange
        let name = "IMG_0001.jpg";

        // Act
        let chosen = with_asset_id(name, 202);

        // Assert
        assert_eq!(chosen, "IMG_0001 (202).jpg");
    }

    #[test]
    fn a_name_without_an_extension_gets_the_suffix_at_its_end() {
        // Arrange
        let names = ["README", ".hidden"];

        // Act
        let chosen: Vec<_> = names.iter().map(|name| with_asset_id(name, 7)).collect();

        // Assert
        assert_eq!(chosen, ["README (7)", ".hidden (7)"]);
    }

    #[test]
    fn an_edit_is_numbered_after_the_edits_before_it() {
        // Arrange
        let names = [
            "a.jpg",
            "a (edited).jpg",
            "a (edited 2).jpg",
            "a (edited x)",
            "a (7).jpg",
        ];

        // Act
        let chosen = names.map(|name| edited(name).take(2).collect::<Vec<_>>());

        // Assert
        assert_eq!(
            chosen,
            [
                ["a (edited).jpg", "a (edited 2).jpg"],
                ["a (edited 2).jpg", "a (edited 3).jpg"],
                ["a (edited 3).jpg", "a (edited 4).jpg"],
                ["a (edited x) (edited)", "a (edited x) (edited 2)"],
                ["a (7) (edited).jpg", "a (7) (edited 2).jpg"],
            ]
        );
    }

    #[test]
    fn a_name_at_the_length_limit_stays_a_valid_name_after_the_suffix() {
        // Arrange
        let name = format!("{}.jpg", "é".repeat(125));

        // Act
        let chosen = with_asset_id(&name, 9_223_372_036_854_775_807);

        // Assert
        assert!(validate_name(&chosen).is_ok(), "{chosen}");
        assert!(chosen.ends_with(" (9223372036854775807).jpg"), "{chosen}");
    }
}
