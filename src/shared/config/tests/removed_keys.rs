//! AZ-4428: the decoder whitelists are fixed in the binary (gate S5); a setting for them is unknown.

use crate::common;

use common::*;
use sc_config::{Reason, TABLE};

const REMOVED: [&str; 2] = ["decoder_format_whitelist", "decoder_codec_whitelist"];

#[test]
fn the_table_has_no_whitelist_key() {
    // Arrange
    // Act
    let present: Vec<&str> = REMOVED
        .into_iter()
        .filter(|key| TABLE.iter().any(|spec| spec.key == *key))
        .collect();

    // Assert
    assert!(present.is_empty(), "{present:?}");
}

#[test]
fn setting_a_whitelist_refuses_the_start_naming_the_variable_for_every_reader() {
    for key in REMOVED {
        for reader in READERS {
            // Arrange
            let mut sources = valid_sources(reader);
            set_key(&mut sources, key, "mov,matroska");
            let variable = format!("SUNNYCLOUD_{}", key.to_ascii_uppercase());

            // Act
            let result = load_reader(reader, &sources);

            // Assert
            assert_eq!(
                problems_of(result),
                vec![problem(&variable, Reason::Unknown)],
                "{key} {reader:?}"
            );
        }
    }
}

#[test]
fn the_refusal_text_names_the_variable_and_calls_it_unknown() {
    // Arrange
    let mut sources = valid_sources(sc_config::Reader::Decoder);
    set_key(&mut sources, "decoder_format_whitelist", "mov");

    // Act
    let text = load_reader(sc_config::Reader::Decoder, &sources)
        .unwrap_err()
        .to_string();

    // Assert
    assert!(
        text.contains("SUNNYCLOUD_DECODER_FORMAT_WHITELIST"),
        "{text}"
    );
    assert!(text.contains("unknown setting"), "{text}");
}
