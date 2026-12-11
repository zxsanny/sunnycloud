//! Who vouches for the server's certificate. Android and iOS also accept a certificate authority the user added to the
//! phone (owner decision, 17 section 5), and then the app shows a warning. sync-core's platform verifier decides
//! whether a connection is made at all; the host is asked here which kind of authority it was.

use thiserror::Error;
#[cfg(feature = "uniffi")]
use tracing::warn;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum ServerTrust {
    System,
    UserAdded,
}

impl ServerTrust {
    pub(crate) fn as_text(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::UserAdded => "user_added",
        }
    }

    pub(crate) fn from_text(text: &str) -> Option<Self> {
        [Self::System, Self::UserAdded]
            .into_iter()
            .find(|trust| trust.as_text() == text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ServerCheck {
    pub trust: ServerTrust,
}

/// The phone does not trust the certificates, or the host could not tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
pub enum TrustError {
    #[error("the server's certificate is not trusted")]
    NotTrusted,
}

#[cfg(feature = "uniffi")]
impl From<uniffi::UnexpectedUniFFICallbackError> for TrustError {
    fn from(_: uniffi::UnexpectedUniFFICallbackError) -> Self {
        warn!("the trust store threw an unexpected exception");
        Self::NotTrusted
    }
}

/// The host's trust store as it is now.
#[cfg_attr(feature = "uniffi", uniffi::export(with_foreign))]
pub trait TrustStore: Send + Sync {
    /// `chain` is DER, the certificate of `host` first. Called at every connection and at the start of every run.
    fn trust_of(&self, host: String, chain: Vec<Vec<u8>>) -> Result<ServerTrust, TrustError>;
}
