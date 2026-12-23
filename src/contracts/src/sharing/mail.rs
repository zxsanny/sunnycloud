//! Mail that the server sends to people (AZ-4758).

use async_trait::async_trait;

use crate::common::Fault;

/// One plain-text message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    pub text: String,
}

/// Hands a message to the operator's mail server. A fault never holds the address.
#[async_trait]
pub trait Mailer: Send + Sync {
    async fn send(&self, mail: &Mail) -> Result<(), Fault>;
}
