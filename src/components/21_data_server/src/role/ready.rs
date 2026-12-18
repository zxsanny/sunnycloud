//! The completeness check of a data server (AZ-4517 AC-5): what a takeover would find missing. The master key and
//! its key check file, the secrets the bundle leaves (replication password, login and slot names), a token the main
//! server accepts, a bundle holding the main server's newest master key, and the main server's release. Settings are checked before the role is
//! built (the command's configuration check), and an enrolment before that.

use std::fmt;

use contracts::{DataServerRunError, KeyError, Keyring};

use super::DataServerRole;
use crate::copy::LinkError;
use crate::fault;
use crate::main_link::MainReadiness;
use crate::receiver::Held;

/// One item a takeover would lack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// The master key file is absent or unreadable as a key.
    Key,
    /// The key check file does not match the key (or the sample of files does not open with it).
    KeyCheck,
    /// A secret the bundle leaves, by its file name.
    Secret(&'static str),
    /// The main server refused this data server's token: revoked, or enrolled under an older database.
    Token,
    /// The main server could not be reached, so the token, bundle and release were not checked.
    MainUnreachable,
    /// No key bundle was ever received.
    KeyBundle,
    /// The main server's newest master key is not among the keys this data server confirmed.
    NewestKey,
    /// This release is not the main server's.
    Release { this: String, main: String },
}

impl Missing {
    /// A stable code for the command's output.
    pub fn code(&self) -> &'static str {
        match self {
            Missing::Key => "key",
            Missing::KeyCheck => "key_check",
            Missing::Secret(_) => "secret",
            Missing::Token => "token",
            Missing::MainUnreachable => "main_unreachable",
            Missing::KeyBundle => "key_bundle",
            Missing::NewestKey => "newest_key",
            Missing::Release { .. } => "release",
        }
    }
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Missing::Key => f.write_str("the master key is missing or not a key"),
            Missing::KeyCheck => f.write_str("the key check file does not match the master key"),
            Missing::Secret(name) => write!(f, "the secret `{name}` is missing"),
            Missing::Token => f.write_str("the main server refuses this data server's token; run the setup again with a new join code"),
            Missing::MainUnreachable => f.write_str("the main server cannot be reached; the token, the bundle and the release were not checked"),
            Missing::KeyBundle => f.write_str("no key bundle was received yet"),
            Missing::NewestKey => f.write_str(
                "the main server's newest master key is not confirmed here yet; the next key refresh fetches it",
            ),
            Missing::Release { this, main } => {
                write!(f, "this release is {this}, the main server's is {main}")
            }
        }
    }
}

impl DataServerRole {
    /// Every item a takeover would lack; empty when none. Reads the key folder and the state folder and asks the
    /// main server for its view; changes nothing.
    pub async fn missing(&self) -> Result<Vec<Missing>, DataServerRunError> {
        let parts = &self.parts;
        let keys = parts.keyring.load_and_verify().await;
        let held = parts.receiver.held().await?;
        let main = parts.link.readiness().await;
        assess(keys, &held, main, &parts.release)
    }
}

/// The items missing from what was read; an unexpected keyring or link failure is the check's own failure.
fn assess(
    keys: Result<Keyring, KeyError>,
    held: &Held,
    main: Result<MainReadiness, LinkError>,
    release: &str,
) -> Result<Vec<Missing>, DataServerRunError> {
    let mut missing = Vec::new();
    match keys {
        Ok(_) => {}
        Err(KeyError::FileMissing | KeyError::WrongLength) => missing.push(Missing::Key),
        Err(
            KeyError::KeyCheckMismatch
            | KeyError::KeyCheckAbsentButBlobsExist
            | KeyError::KeyCheckSampleFailed { .. },
        ) => missing.push(Missing::KeyCheck),
        Err(error) => {
            return Err(DataServerRunError::Unexpected(fault::caused(
                "master key not read for the check",
                None,
                error,
            )));
        }
    }
    missing.extend(held.missing_secrets.iter().copied().map(Missing::Secret));
    if held.version.is_none() {
        missing.push(Missing::KeyBundle);
    }
    match main {
        Ok(main) => {
            if !main.newest_key_held {
                missing.push(Missing::NewestKey);
            }
            if main.release != release {
                missing.push(Missing::Release {
                    this: release.to_owned(),
                    main: main.release,
                });
            }
        }
        Err(LinkError::Refused) => missing.push(Missing::Token),
        Err(LinkError::Unreachable) => missing.push(Missing::MainUnreachable),
        Err(error) => {
            return Err(DataServerRunError::Unexpected(fault::caused(
                "main server view not read for the check",
                None,
                error,
            )));
        }
    }
    Ok(missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main(release: &str, newest_key_held: bool) -> Result<MainReadiness, LinkError> {
        Ok(MainReadiness {
            release: release.to_owned(),
            newest_key_held,
        })
    }

    fn held(version: Option<i64>, missing_secrets: Vec<&'static str>) -> Held {
        Held {
            version,
            missing_secrets,
        }
    }

    fn ring() -> Keyring {
        Keyring {
            current_key_id: 1,
            key_ids: vec![1],
        }
    }

    #[test]
    fn a_ready_data_server_lacks_nothing() {
        // Arrange
        let view = main("1.2.0", true);

        // Act
        let missing = assess(Ok(ring()), &held(Some(4), Vec::new()), view, "1.2.0");

        // Assert
        assert_eq!(missing.expect("checked"), Vec::new());
    }

    #[test]
    fn every_missing_item_is_listed_together() {
        // Arrange
        let view = main("1.3.0", false);
        let state = held(Some(4), vec!["replication_password", "replication_slot"]);

        // Act
        let missing = assess(Err(KeyError::KeyCheckMismatch), &state, view, "1.2.0");

        // Assert
        assert_eq!(
            missing.expect("checked"),
            vec![
                Missing::KeyCheck,
                Missing::Secret("replication_password"),
                Missing::Secret("replication_slot"),
                Missing::NewestKey,
                Missing::Release {
                    this: "1.2.0".to_owned(),
                    main: "1.3.0".to_owned()
                },
            ]
        );
    }

    #[test]
    fn a_refused_token_an_absent_key_and_no_bundle_are_named() {
        // Arrange
        let state = held(None, Vec::new());

        // Act
        let missing = assess(
            Err(KeyError::FileMissing),
            &state,
            Err(LinkError::Refused),
            "1.2.0",
        );

        // Assert
        assert_eq!(
            missing.expect("checked"),
            vec![Missing::Key, Missing::KeyBundle, Missing::Token]
        );
    }
}
