use sc_clock::Timestamp;

use crate::consts::collision_suffix;
use crate::name::{MAX_NAME_BYTES, ValidName, is_bidi_control};
use crate::sealed::{MAX_LONG_SEALED_NAME_BYTES, is_long_sealed_name};
use crate::utc::format_minute;

/// An extension (text from the last dot, dot included) longer than this is not treated as one: the whole
/// name is the stem. Keeps the fixed part of the copy name bounded so every name has room for a stem.
pub const MAX_EXTENSION_BYTES: usize = 64;

const HEAD: &str = " (conflict copy ";
const TAIL: &str = ")";

/// Builds `stem (conflict copy YYYY-MM-DD HH-MM device).ext` (UTC); the one place conflict-copy names are
/// made. The label has `/`, `.`, NUL, control and bidi characters replaced by `_` (a dot would pass for the start of an
/// extension when the copy is copied, and the name before it would be cut); the extension (from the last
/// dot, when it is not the first character) is kept; the result is at most 255 bytes (1,483 for the long form of an
/// encrypted name), the label being cut first and then the stem, on character boundaries; an empty label drops the label part. `number` 1 is the
/// name without a number; ` (2)`, ` (3)` goes before the extension. Always passes
/// `validate_stored_name`, and two
/// numbers never give the same name. The caller looks for a number that is free in its folder.
pub fn conflict_copy_name(
    contested: &ValidName,
    at: Timestamp,
    device_label: &str,
    number: u64,
) -> ValidName {
    let limit = if is_long_sealed_name(contested.as_str()) {
        MAX_LONG_SEALED_NAME_BYTES
    } else {
        MAX_NAME_BYTES
    };
    let (stem, extension) = split_extension(contested.as_str());
    let suffix = if number == 1 {
        String::new()
    } else {
        collision_suffix(number)
    };
    ValidName::new_unchecked(assemble(
        stem,
        extension,
        &format_minute(at),
        &sanitise_label(device_label),
        &suffix,
        limit,
    ))
}

fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= MAX_EXTENSION_BYTES => name.split_at(dot),
        _ => (name, ""),
    }
}

fn sanitise_label(label: &str) -> String {
    label
        .chars()
        .map(|c| {
            if matches!(c, '/' | '.' | '\0') || c.is_control() || is_bidi_control(c) {
                '_'
            } else {
                c
            }
        })
        .collect()
}

fn assemble(
    stem: &str,
    extension: &str,
    when: &str,
    label: &str,
    suffix: &str,
    limit: usize,
) -> String {
    let fixed = HEAD.len() + when.len() + TAIL.len() + suffix.len() + extension.len();
    let room = limit.saturating_sub(fixed);
    let stem = truncate_on_boundary(stem, room);
    // " " + label needs at least two bytes of room after the stem.
    let label_room = room.saturating_sub(stem.len()).saturating_sub(1);
    let label = truncate_on_boundary(label, label_room);
    let label_part = if label.is_empty() {
        String::new()
    } else {
        format!(" {label}")
    };
    format!("{stem}{HEAD}{when}{label_part}{TAIL}{suffix}{extension}")
}

fn truncate_on_boundary(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let cut = (0..=max_bytes)
        .rev()
        .find(|&i| s.is_char_boundary(i))
        .unwrap_or(0);
    &s[..cut]
}
