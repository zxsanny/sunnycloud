//! The operator's mail account (AZ-4758): `MailConfig` from the settings `smtp_*` and `mail_from`, and `SmtpMailer`,
//! which opens one TLS connection for each message. Port 465 is TLS from the first byte; any other port must offer
//! STARTTLS. Nothing is ever sent in the clear.

use std::time::Duration;

use contracts::{Fault, Mail, Mailer, async_trait};
use lettre::address::AddressError;
use lettre::message::header::ContentType;
use lettre::message::{Mailbox, Message};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use sc_config::{KeyProblem, Reason, Secret, Settings};
use thiserror::Error;

const IMPLICIT_TLS_PORT: u16 = 465;
const SENDER_NAME: &str = "sunnycloud";
/// For each step of the exchange with the mail server. The person who shares waits for the answer.
const STEP_TIMEOUT: Duration = Duration::from_secs(5);
/// For the whole exchange.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
pub struct MailConfig {
    host: String,
    port: u16,
    username: String,
    password: Secret<String>,
    from: Address,
}

impl MailConfig {
    /// `None` while no key is set: the server then sends no mail. With some of them set, every problem names its key.
    /// The sender is `mail_from`, else the user name.
    pub fn from_settings(settings: &Settings) -> Result<Option<Self>, Vec<KeyProblem>> {
        let text = |value: &Option<String>| value.clone().filter(|text| !text.trim().is_empty());
        let host = text(&settings.smtp_host);
        let username = text(&settings.smtp_username);
        let password = settings.smtp_password.clone();
        if host.is_none() && username.is_none() && password.is_none() {
            return Ok(None);
        }
        let mut problems: Vec<KeyProblem> = [
            ("smtp_host", host.is_none()),
            ("smtp_username", username.is_none()),
            ("smtp_password", password.is_none()),
        ]
        .into_iter()
        .filter(|(_, missing)| *missing)
        .map(|(key, _)| KeyProblem::new(key, Reason::MissingRequired))
        .collect();
        let port = u16::try_from(settings.smtp_port).ok();
        if port.is_none() {
            problems.push(KeyProblem::new("smtp_port", Reason::WrongType));
        }
        let from = text(&settings.mail_from).or_else(|| username.clone());
        let from = from.and_then(|from| from.trim().parse::<Address>().ok());
        if from.is_none() && username.is_some() {
            problems.push(KeyProblem::new("mail_from", Reason::WrongType));
        }
        match (host, port, username, password, from) {
            (Some(host), Some(port), Some(username), Some(password), Some(from)) => {
                Ok(Some(MailConfig {
                    host,
                    port,
                    username,
                    password,
                    from,
                }))
            }
            _ => Err(problems),
        }
    }
}

#[derive(Debug, Error)]
enum SendError {
    #[error("the address is malformed")]
    Address(#[source] AddressError),
    #[error("the message could not be built")]
    Message(#[source] lettre::error::Error),
    #[error("the mail server did not answer in time")]
    TimedOut,
    /// A refusal may repeat the address, so only its class and code are kept.
    #[error("the mail server refused the message or could not be reached ({class}, code {code})")]
    Smtp { class: &'static str, code: String },
}

pub struct SmtpMailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl SmtpMailer {
    /// Opens no connection.
    pub fn new(config: &MailConfig) -> Result<Self, lettre::transport::smtp::Error> {
        let builder = if config.port == IMPLICIT_TLS_PORT {
            AsyncSmtpTransport::<Tokio1Executor>::relay(&config.host)
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.host)
        }?;
        let transport = builder
            .port(config.port)
            .credentials(Credentials::new(
                config.username.clone(),
                config.password.expose().clone(),
            ))
            .timeout(Some(STEP_TIMEOUT))
            .build();
        Ok(SmtpMailer {
            transport,
            from: Mailbox::new(Some(SENDER_NAME.to_owned()), config.from.clone()),
        })
    }
}

fn message(from: &Mailbox, mail: &Mail) -> Result<Message, SendError> {
    let to: Address = mail.to.parse().map_err(SendError::Address)?;
    Message::builder()
        .from(from.clone())
        .to(Mailbox::new(None, to))
        .subject(mail.subject.clone())
        .header(ContentType::TEXT_PLAIN)
        .body(mail.text.clone())
        .map_err(SendError::Message)
}

fn smtp_error(error: &lettre::transport::smtp::Error) -> SendError {
    let class = if error.is_permanent() {
        "refused"
    } else if error.is_transient() {
        "refused for now"
    } else if error.is_tls() {
        "tls"
    } else if error.is_timeout() {
        "timeout"
    } else {
        "connection"
    };
    SendError::Smtp {
        class,
        code: error
            .status()
            .map_or_else(|| "none".to_owned(), |code| code.to_string()),
    }
}

#[async_trait]
impl Mailer for SmtpMailer {
    async fn send(&self, mail: &Mail) -> Result<(), Fault> {
        let message = message(&self.from, mail)?;
        match tokio::time::timeout(SEND_TIMEOUT, self.transport.send(message)).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(error)) => Err(Box::new(smtp_error(&error))),
            Err(_) => Err(Box::new(SendError::TimedOut)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_plain_text_with_one_receiver_and_no_injected_header() {
        // Arrange
        let from = Mailbox::new(
            Some(SENDER_NAME.to_owned()),
            "cloud@example.test".parse().expect("address"),
        );
        let mail = |to: &str| Mail {
            to: to.to_owned(),
            subject: "Mia shared a vault\r\nBcc: other@example.test".to_owned(),
            text: "Hello".to_owned(),
        };

        // Act
        let good = message(&from, &mail("noa@example.test")).expect("message");
        let bad = message(&from, &mail("noa@example.test\r\nBcc: other@example.test"));

        // Assert
        let raw = String::from_utf8(good.formatted()).expect("text");
        assert!(raw.contains("To: noa@example.test\r\n"), "{raw}");
        assert!(!raw.contains("\r\nBcc:"), "{raw}");
        assert_eq!(good.envelope().to().len(), 1);
        assert!(matches!(bad, Err(SendError::Address(_))));
    }
}
