//! Entries of a vault in the form that a client gives them (`vault_format.md`); the content means nothing.

/// A name in the form of an encrypted one, different for a different `label` of letters, digits, `-` and `_`.
pub fn sealed_name(label: &str) -> String {
    format!("{label:A<216}")
}

/// `client_meta` in the form of an encrypted file's, different for a different `fill`.
pub fn envelope(fill: char) -> String {
    format!(r#"{{"vault_envelope":"{}"}}"#, fill.to_string().repeat(160))
}
