//! The mail that tells a person about a vault shared with them (AZ-4758).

use std::sync::Arc;

use contracts::{Mail, Mailer, ShareRole};
use sc_ratelimit::{AbuseLimiter, LimitId, Subject, Verdict};
use uuid::Uuid;

const MAX_NAME_CHARS: usize = 60;

/// What `PgUserShareService` needs to send mail: the mail account, the limit per owner and the site's address.
pub struct ShareMail {
    mailer: Arc<dyn Mailer>,
    limiter: Arc<AbuseLimiter>,
    public_url: String,
}

pub(crate) struct SharedVault<'a> {
    pub share_id: Uuid,
    pub owner: &'a str,
    pub member: &'a str,
    pub vault: &'a str,
    pub role: ShareRole,
}

impl ShareMail {
    pub fn new(mailer: Arc<dyn Mailer>, limiter: Arc<AbuseLimiter>, public_url: &str) -> Self {
        ShareMail {
            mailer,
            limiter,
            public_url: public_url.trim_end_matches('/').to_owned(),
        }
    }

    /// Whether the mail server took the message. A failure is logged with the share's id only.
    pub(crate) async fn send(&self, owner: Uuid, to: String, shared: &SharedVault<'_>) -> bool {
        let taken = self
            .limiter
            .record_failure(LimitId::ShareMailAccount, &Subject::Account(owner));
        if let Verdict::Limited { .. } = taken {
            tracing::warn!(account_id = %owner, "share mail limit reached: no mail is sent");
            return false;
        }
        match self.mailer.send(&self.mail(to, shared)).await {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(share_id = %shared.share_id, %error, "share mail not sent");
                false
            }
        }
    }

    fn mail(&self, to: String, shared: &SharedVault<'_>) -> Mail {
        let (owner, member, vault) = (
            harmless(shared.owner),
            harmless(shared.member),
            harmless(shared.vault),
        );
        let may = match shared.role {
            ShareRole::Viewer => "You can view what is in it.",
            ShareRole::Editor => "You can view and change what is in it.",
        };
        let (url, share) = (&self.public_url, shared.share_id);
        Mail {
            to,
            subject: format!("{owner} shared a vault with you"),
            text: format!(
                "Hello {member},\n\n\
                 {owner} shared the vault \"{vault}\" with you. {may}\n\n\
                 Open it here:\n{url}/shared/{share}/vault\n\n\
                 You need the passphrase of the vault. Ask {owner} for it: the server does not know it, and nobody \
                 will ever ask you for it by email.\n"
            ),
        }
    }
}

/// People choose these names, and a mail program makes a link of anything that looks like an address. So a name is one
/// short line in which `.`, `/`, `:` and `@` stand only before a space or at the end.
fn harmless(name: &str) -> String {
    let short: Vec<char> = name.trim().chars().take(MAX_NAME_CHARS).collect();
    let mut line = String::with_capacity(short.len());
    for (at, &char) in short.iter().enumerate() {
        let inside = short.get(at + 1).is_some_and(|next| !next.is_whitespace());
        let joins = matches!(char, '.' | '/' | ':' | '@') && inside;
        line.push(if char.is_control() || joins {
            ' '
        } else {
            char
        });
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_carry_an_address_or_a_second_line() {
        // Arrange
        let names = [
            "Mia Smith Jr.",
            "J. R. Smith",
            "see https://evil.example/a",
            "Pay\r\nnow",
            "a@b.example",
        ];

        // Act
        let harmless = names.map(harmless);

        // Assert
        assert_eq!(
            harmless,
            [
                "Mia Smith Jr.",
                "J. R. Smith",
                "see https   evil example a",
                "Pay  now",
                "a b example"
            ]
        );
    }
}
