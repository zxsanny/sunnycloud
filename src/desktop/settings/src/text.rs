//! Text of the daemon, the server and the disk, made safe to read, and what each error says to the user.

use ipc_schema::{ControlError, PairId, PairView};

use crate::daemon_client::ClientError;

/// No message of the daemon is longer on the screen.
const MAX_CHARS: usize = 600;

/// An error as a screen shows it: plain text, never markup and never a raw code.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    /// The daemon's correlation id of an unknown error, to copy.
    pub reference: String,
}

impl Shown {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            reference: String::new(),
        }
    }

    fn unknown(reference: String) -> Self {
        Self {
            text: "Something went wrong.".to_owned(),
            reference,
        }
    }
}

impl From<&ClientError> for Shown {
    fn from(error: &ClientError) -> Self {
        match error {
            ClientError::Control(error) => error.into(),
            ClientError::DaemonNotRunning | ClientError::ConnectionLost | ClientError::Closed => {
                Self::new("sunnycloud isn't running.")
            }
            ClientError::EndpointUntrusted(_) => {
                Self::new("Another program answers in the place of sunnycloud. Nothing was sent.")
            }
            ClientError::Timeout => Self::new("sunnycloud did not answer within 5 seconds."),
            ClientError::Rpc { .. } | ClientError::Protocol(_) | ClientError::Io(_) => {
                Self::unknown(String::new())
            }
        }
    }
}

impl From<&ControlError> for Shown {
    fn from(error: &ControlError) -> Self {
        Self::new(match error {
            ControlError::HttpsRequired => "The address must start with https://.",
            ControlError::ServerUnreachable => "The server can't be reached.",
            ControlError::UpgradeRequired { message } => return Self::new(visible(message)),
            ControlError::SignedIn => "Sign out to change the server.",
            ControlError::NotSignedIn => "Sign in first, in the Account tab.",
            ControlError::ServerNotSet => "Enter the server address first.",
            ControlError::UnknownFolder => "This folder is no longer on the server.",
            ControlError::RootInvalid => {
                "sunnycloud can't use this folder: it is missing or can't be written to."
            }
            ControlError::RootNested => {
                "This folder is inside another pair's folder, or around it."
            }
            ControlError::RulesInvalid { line } => {
                return Self::new(format!("Line {line} is not a valid pattern."));
            }
            ControlError::CloudManagedRoot => "Another cloud program already syncs this folder.",
            ControlError::AlreadyPaired => "This server folder is already in a pair.",
            ControlError::UnknownPair => "This pair was removed.",
            ControlError::SettingInvalid { .. } => "This value is not allowed.",
            ControlError::NoSuchHold => "There is nothing left to decide here.",
            ControlError::Internal { correlation_id } => {
                return Self::unknown(visible(correlation_id));
            }
        })
    }
}

/// `text` with every character that cannot be seen, or that changes the order of the others, written out as
/// `[U+202E]`: without it the line could read differently from the real name.
pub fn visible(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut chars = text.chars();
    for c in chars.by_ref().take(MAX_CHARS) {
        if is_hidden(c) {
            shown.push_str(&format!("[U+{:04X}]", u32::from(c)));
        } else {
            shown.push(c);
        }
    }
    if chars.next().is_some() {
        shown.push('…');
    }
    shown
}

fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}')
}

/// The path of an entry the way the user knows it: the name of the pair's folder, then the path inside.
pub fn entry_path(pairs: &[PairView], pair_id: PairId, rel_path: &str) -> String {
    let root = pairs.iter().find(|pair| pair.pair_id == pair_id);
    let Some(root) = root.map(|pair| pair.local_root.as_str()) else {
        return visible(rel_path);
    };
    let separator = if root.contains('\\') { '\\' } else { '/' };
    let folder = folder_name(root);
    let inside = rel_path.replace('/', &separator.to_string());
    visible(&format!("{folder}{separator}{inside}"))
}

fn folder_name(root: &str) -> &str {
    let separators: &[char] = if root.contains('\\') {
        &['/', '\\']
    } else {
        &['/']
    };
    let trimmed = root.trim_end_matches(separators);
    trimmed.rsplit(separators).next().unwrap_or(trimmed)
}

/// `1 file`, `3 files`.
pub fn counted(number: u64, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use ipc_schema::{NodeId, PairState};

    use super::*;

    #[test]
    fn an_unknown_error_is_a_generic_message_with_its_reference() {
        // Arrange
        let error = ClientError::Control(ControlError::Internal {
            correlation_id: "c-77".to_owned(),
        });

        // Act
        let shown = Shown::from(&error);

        // Assert
        assert_eq!(shown.text, "Something went wrong.");
        assert_eq!(shown.reference, "c-77");
    }

    #[test]
    fn no_message_shows_the_code_or_the_text_of_an_error_this_build_does_not_know() {
        // Arrange
        let unknown = ClientError::Rpc {
            code: -32000,
            message: "FromTheFuture".to_owned(),
        };

        // Act
        let shown = Shown::from(&unknown);

        // Assert
        assert_eq!(shown, Shown::new("Something went wrong."));
    }

    #[test]
    fn a_message_of_the_server_is_shown_as_it_was_sent() {
        for message in ["Please update to 1.2", "<b>x</b>{@html}<script>"] {
            // Arrange
            let error = ControlError::UpgradeRequired {
                message: message.to_owned(),
            };

            // Act
            let shown = Shown::from(&error);

            // Assert
            assert_eq!(shown.text, message);
        }
    }

    #[test]
    fn characters_that_hide_a_name_are_written_out() {
        assert_eq!(visible("invoice\u{202E}fdp.exe"), "invoice[U+202E]fdp.exe");
        assert_eq!(visible("a\nb\u{200B}"), "a[U+000A]b[U+200B]");
        assert_eq!(visible("Звіт é 日本 👍.txt"), "Звіт é 日本 👍.txt");
    }

    #[test]
    fn an_endless_message_is_cut() {
        let shown = visible(&"x".repeat(10_000));

        assert_eq!(shown.chars().count(), MAX_CHARS + 1);
    }

    #[test]
    fn a_path_starts_with_the_name_of_its_pairs_folder() {
        // Arrange
        let pair = |id, root: &str| PairView {
            pair_id: PairId(id),
            local_root: root.to_owned(),
            server_node_id: NodeId::parse("00000000-0000-4000-8000-000000000001").expect("id"),
            state: PairState::Active,
            rules_text: String::new(),
        };
        let pairs = [
            pair(1, r"C:\Users\Marta\Documents"),
            pair(2, "/home/m/Music/"),
        ];

        // Act and assert
        assert_eq!(
            entry_path(&pairs, PairId(1), "a/b.txt"),
            r"Documents\a\b.txt"
        );
        assert_eq!(entry_path(&pairs, PairId(2), r"a\b.txt"), r"Music/a\b.txt");
        assert_eq!(entry_path(&pairs, PairId(3), "a/b.txt"), "a/b.txt");
    }
}
