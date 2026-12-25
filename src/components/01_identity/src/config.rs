use std::time::Duration;

use sc_config::{Environment, KeyProblem, Reason, Secret, Settings};

const PROVIDER_KINDS: [&str; 3] = ["github", "oidc", "apple"];
/// Apple Team IDs are 10 characters, letters and digits.
const APPLE_TEAM_ID_LEN: usize = 10;

/// One configured sign-in provider.
#[derive(Debug, Clone)]
pub struct ProviderConfig {
    /// The key the provider is addressed by in callback paths.
    pub key: String,
    /// `github`, `oidc` or `apple`; any other text is refused by [`IdentityConfig::validate`].
    pub kind: String,
    /// OIDC issuer; for `github` an override of the provider's base URL (used to point at mock-idp); for
    /// `apple` an override of `https://appleid.apple.com`.
    pub issuer: Option<String>,
    /// For `apple` the Services ID.
    pub client_id: String,
    /// For `apple` the contents of the `.p8` private key file; the client secret sent to Apple is derived from
    /// it for every exchange.
    pub client_secret: Secret<String>,
    /// `apple` only: the 10-character Team ID, the `iss` of the client-secret JWT.
    pub team_id: Option<String>,
    /// `apple` only: the key id of the `.p8` key, the `kid` header of the client-secret JWT.
    pub key_id: Option<String>,
}

impl ProviderConfig {
    /// Whether this is Google, by its issuer.
    pub(crate) fn is_google(&self) -> bool {
        self.issuer
            .as_deref()
            .is_some_and(|issuer| issuer.trim_end_matches('/') == GOOGLE_ISSUER)
    }
}

/// Google's issuer and revocation endpoint, the defaults of [`GoogleDriveConfig`].
pub const GOOGLE_ISSUER: &str = "https://accounts.google.com";
pub const GOOGLE_REVOCATION_URL: &str = "https://oauth2.googleapis.com/revoke";

/// The Google OAuth client of the Drive import (AZ-4722), from the secret files `google_drive_client_id` and
/// `google_drive_client_secret`. Absent, the import is off.
#[derive(Debug, Clone)]
pub struct GoogleDriveConfig {
    pub client_id: Secret<String>,
    pub client_secret: Secret<String>,
    /// [`GOOGLE_ISSUER`]; a test points it at its in-process provider.
    pub issuer: String,
    /// [`GOOGLE_REVOCATION_URL`]; a test points it at its in-process provider.
    pub revocation_url: String,
}

/// The identity section of the key table, typed. Defaults and per-key ranges come from `sc_config`.
#[derive(Debug, Clone)]
pub struct IdentityConfig {
    pub environment: Environment,
    pub public_url: String,
    pub providers: Vec<ProviderConfig>,
    pub email_allowlist: Vec<String>,
    /// The server sends mail (AZ-4758), so it reads and keeps the verified address of each sign-in.
    pub sends_mail: bool,
    /// Open sign-up creates accounts while fewer than this many exist; 0 makes the server invite-only.
    pub sign_up_account_limit: u64,
    pub access_token_ttl: Duration,
    pub refresh_token_ttl: Duration,
    pub refresh_reuse_grace: Duration,
    pub session_cache_ttl: Duration,
    pub session_last_seen_interval: Duration,
    pub device_code_ttl: Duration,
    pub device_poll_interval: Duration,
    pub oauth_state_ttl: Duration,
    pub login_code_ttl: Duration,
    pub invite_ttl: Duration,
    pub setup_token_ttl: Duration,
    pub provider_timeout: Duration,
    /// How often each person's sign-in is checked with its provider (AZ-4824).
    pub sign_in_check_interval: Duration,
    /// Whether sign-ins of the OpenID provider are checked; `None`: only when it is Google.
    pub oidc_sign_in_check: Option<bool>,
    pub device_grant_ip_limit: Option<u64>,
    pub invalid_token_ip_limit: Option<u64>,
    pub geoip_db_path: Option<String>,
    pub allow_plain_http_dev: bool,
    /// The settings keys a partly configured provider lacks, in table order; [`IdentityConfig::validate`]
    /// refuses each as `MissingRequired`. Empty when every provider is configured whole or not at all.
    pub missing_provider_keys: Vec<&'static str>,
    /// `None` while the Drive import is off.
    pub google_drive: Option<GoogleDriveConfig>,
    /// The one Drive client file that is unset while the other is set; refused as `MissingRequired`.
    pub missing_google_drive_key: Option<&'static str>,
}

impl IdentityConfig {
    /// A provider is configured when all of its keys are set. One with only some of them set is not built: its
    /// unset keys go to `missing_provider_keys`, and [`IdentityConfig::validate`] refuses the start naming each.
    pub fn from_settings(settings: &Settings) -> Self {
        let (providers, missing_provider_keys) = read_providers(PROVIDERS, settings);
        let (google_drive, missing_google_drive_key) = read_google_drive(settings);
        IdentityConfig {
            environment: settings.environment,
            public_url: settings.public_url.clone(),
            providers,
            email_allowlist: settings.allowlist_emails.clone().unwrap_or_default(),
            sends_mail: settings.smtp_password.is_some(),
            sign_up_account_limit: settings.sign_up_account_limit,
            access_token_ttl: settings.access_token_ttl.get(),
            refresh_token_ttl: settings.refresh_token_ttl.get(),
            refresh_reuse_grace: settings.refresh_reuse_grace.get(),
            session_cache_ttl: settings.session_cache_ttl.get(),
            session_last_seen_interval: settings.session_last_seen_interval.get(),
            device_code_ttl: settings.device_code_ttl.get(),
            device_poll_interval: settings.device_poll_interval.get(),
            oauth_state_ttl: settings.oauth_state_ttl.get(),
            login_code_ttl: settings.login_code_ttl.get(),
            invite_ttl: settings.invite_ttl.get(),
            setup_token_ttl: settings.setup_token_ttl.get(),
            provider_timeout: settings.provider_timeout.get(),
            sign_in_check_interval: settings.sign_in_check_interval.get(),
            oidc_sign_in_check: settings.oidc_sign_in_check,
            device_grant_ip_limit: settings.device_grant_ip_limit,
            invalid_token_ip_limit: settings.invalid_token_ip_limit,
            geoip_db_path: settings.geoip_db_path.clone(),
            allow_plain_http_dev: settings.allow_plain_http_dev,
            missing_provider_keys,
            google_drive,
            missing_google_drive_key,
        }
    }

    /// Without an allowlist and without mail no email is read at all.
    pub(crate) fn reads_email(&self) -> bool {
        self.sends_mail || !self.email_allowlist.is_empty()
    }

    /// Start validation: every problem, each naming its key. The duration ceilings are `sc_config`'s, bound in
    /// every environment while the settings load.
    pub fn validate(&self) -> Vec<KeyProblem> {
        let mut problems = Vec::new();
        self.check_public_url(&mut problems);
        self.check_providers(&mut problems);
        if let Some(key) = self.missing_google_drive_key {
            problems.push(KeyProblem::new(key, Reason::MissingRequired));
        }
        problems
    }

    /// `https`, or `http` only with the development flag, and the flag never in production. A relative or
    /// other-scheme URL is malformed.
    fn check_public_url(&self, problems: &mut Vec<KeyProblem>) {
        if self.allow_plain_http_dev && self.environment == Environment::Production {
            problems.push(KeyProblem::new(
                "allow_plain_http_dev",
                Reason::ForbiddenInRelease,
            ));
        }
        let lower = self.public_url.to_ascii_lowercase();
        let reason = if lower.starts_with("https://") {
            return;
        } else if lower.starts_with("http://") {
            if self.allow_plain_http_dev {
                return;
            }
            Reason::ForbiddenInRelease
        } else {
            Reason::WrongType
        };
        problems.push(KeyProblem::new("public_url", reason));
    }

    /// A partly configured provider is refused by its unset keys; `providers` is refused only when no provider
    /// key is set at all, since the named keys already say what is missing.
    fn check_providers(&self, problems: &mut Vec<KeyProblem>) {
        for key in &self.missing_provider_keys {
            problems.push(KeyProblem::new(*key, Reason::MissingRequired));
        }
        if self.providers.is_empty() && self.missing_provider_keys.is_empty() {
            problems.push(KeyProblem::new("providers", Reason::MissingRequired));
        }
        for (index, provider) in self.providers.iter().enumerate() {
            if !PROVIDER_KINDS.contains(&provider.kind.as_str()) {
                problems.push(KeyProblem::new(
                    format!("providers[{index}].kind"),
                    Reason::WrongType,
                ));
            } else if provider.kind == "apple" {
                check_apple(index, provider, problems);
            }
        }
    }
}

/// An `apple` provider needs its `.p8` key, its 10-character Team ID and its key id; each problem names the
/// provider's entry (whether the key file parses is checked when the client is built).
fn check_apple(index: usize, provider: &ProviderConfig, problems: &mut Vec<KeyProblem>) {
    let mut missing = |field: &str, reason: Reason| {
        problems.push(KeyProblem::new(
            format!("providers[{index}].{field}"),
            reason,
        ));
    };
    if provider.client_secret.expose().trim().is_empty() {
        missing("client_secret", Reason::MissingRequired);
    }
    match provider.team_id.as_deref() {
        None | Some("") => missing("team_id", Reason::MissingRequired),
        Some(team_id) if !is_team_id(team_id) => missing("team_id", Reason::WrongType),
        Some(_) => {}
    }
    if provider.key_id.as_deref().is_none_or(str::is_empty) {
        missing("key_id", Reason::MissingRequired);
    }
}

/// What a settings key fills in its provider's [`ProviderConfig`].
#[derive(Debug, Clone, Copy)]
enum Role {
    Issuer,
    ClientId,
    ClientSecret,
    TeamId,
    KeyId,
}

/// One settings key of a provider, read as text.
#[derive(Clone, Copy)]
struct ProviderKey {
    key: &'static str,
    role: Role,
    get: fn(&Settings) -> Option<String>,
}

/// A provider and every settings key it needs. The refusal of a partly configured provider and the build of a
/// configured one both read this table, so a key listed here is required by both.
struct ProviderSpec {
    kind: &'static str,
    keys: &'static [ProviderKey],
}

const fn key(key: &'static str, role: Role, get: fn(&Settings) -> Option<String>) -> ProviderKey {
    ProviderKey { key, role, get }
}

fn secret_text(value: &Option<Secret<String>>) -> Option<String> {
    value.as_ref().map(|secret| secret.expose().clone())
}

/// In the order the refusal lists the keys and the providers are built.
const PROVIDERS: &[ProviderSpec] = &[
    ProviderSpec {
        kind: "github",
        keys: &[
            key("github_client_id", Role::ClientId, |settings| {
                settings.github_client_id.clone()
            }),
            key(
                "provider_github_client_secret",
                Role::ClientSecret,
                |settings| secret_text(&settings.provider_github_client_secret),
            ),
        ],
    },
    ProviderSpec {
        kind: "oidc",
        keys: &[
            key("oidc_issuer", Role::Issuer, |settings| {
                settings.oidc_issuer.clone()
            }),
            key("oidc_client_id", Role::ClientId, |settings| {
                settings.oidc_client_id.clone()
            }),
            key(
                "provider_oidc_client_secret",
                Role::ClientSecret,
                |settings| secret_text(&settings.provider_oidc_client_secret),
            ),
        ],
    },
    ProviderSpec {
        kind: "apple",
        keys: &[
            key("apple_client_id", Role::ClientId, |settings| {
                settings.apple_client_id.clone()
            }),
            key("apple_team_id", Role::TeamId, |settings| {
                settings.apple_team_id.clone()
            }),
            key("apple_key_id", Role::KeyId, |settings| {
                settings.apple_key_id.clone()
            }),
            key("apple_p8", Role::ClientSecret, |settings| {
                secret_text(&settings.apple_p8)
            }),
        ],
    },
];

enum ProviderState {
    /// None of the provider's keys is set.
    Absent,
    /// Some keys are set: the unset ones.
    Partial(Vec<&'static str>),
    Whole(ProviderConfig),
}

impl ProviderSpec {
    fn read(&self, settings: &Settings) -> ProviderState {
        let values: Vec<(&ProviderKey, Option<String>)> = self
            .keys
            .iter()
            .map(|key| (key, (key.get)(settings)))
            .collect();
        if values.iter().all(|(_, value)| value.is_none()) {
            return ProviderState::Absent;
        }
        let unset: Vec<&'static str> = values
            .iter()
            .filter(|(_, value)| value.is_none())
            .map(|(key, _)| key.key)
            .collect();
        if !unset.is_empty() {
            return ProviderState::Partial(unset);
        }
        let mut provider = ProviderConfig {
            key: self.kind.to_owned(),
            kind: self.kind.to_owned(),
            issuer: None,
            client_id: String::new(),
            client_secret: Secret::default(),
            team_id: None,
            key_id: None,
        };
        for (key, value) in values {
            let Some(value) = value else { continue };
            match key.role {
                Role::Issuer => provider.issuer = Some(value),
                Role::ClientId => provider.client_id = value,
                Role::ClientSecret => provider.client_secret = Secret::new(value),
                Role::TeamId => provider.team_id = Some(value),
                Role::KeyId => provider.key_id = Some(value),
            }
        }
        ProviderState::Whole(provider)
    }
}

/// The configured providers of `table`, and the unset keys of the partly configured ones.
fn read_providers(
    table: &[ProviderSpec],
    settings: &Settings,
) -> (Vec<ProviderConfig>, Vec<&'static str>) {
    let mut providers = Vec::new();
    let mut missing = Vec::new();
    for spec in table {
        match spec.read(settings) {
            ProviderState::Absent => {}
            ProviderState::Partial(unset) => missing.extend(unset),
            ProviderState::Whole(provider) => providers.push(provider),
        }
    }
    (providers, missing)
}

/// Both Drive client files set: the import is on; one alone: the other is named as missing.
fn read_google_drive(settings: &Settings) -> (Option<GoogleDriveConfig>, Option<&'static str>) {
    match (
        &settings.google_drive_client_id,
        &settings.google_drive_client_secret,
    ) {
        (Some(client_id), Some(client_secret)) => (
            Some(GoogleDriveConfig {
                client_id: client_id.clone(),
                client_secret: client_secret.clone(),
                issuer: GOOGLE_ISSUER.to_owned(),
                revocation_url: GOOGLE_REVOCATION_URL.to_owned(),
            }),
            None,
        ),
        (Some(_), None) => (None, Some("google_drive_client_secret")),
        (None, Some(_)) => (None, Some("google_drive_client_id")),
        (None, None) => (None, None),
    }
}

fn is_team_id(text: &str) -> bool {
    text.len() == APPLE_TEAM_ID_LEN && text.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_config::{ApiSettings, ConfigSources, TABLE, load};

    /// GitHub as in [`PROVIDERS`], plus one more key of the table: `oidc_issuer`.
    const GITHUB_WITH_ISSUER: &[ProviderSpec] = &[ProviderSpec {
        kind: "github",
        keys: &[
            key("github_client_id", Role::ClientId, |s| {
                s.github_client_id.clone()
            }),
            key("provider_github_client_secret", Role::ClientSecret, |s| {
                secret_text(&s.provider_github_client_secret)
            }),
            key("oidc_issuer", Role::Issuer, |s| s.oidc_issuer.clone()),
        ],
    }];

    /// The API settings with GitHub's two keys and `extra` set; the required secrets get sample files.
    fn settings(extra: &[(&str, &str)]) -> (tempfile::TempDir, std::sync::Arc<ApiSettings>) {
        let dir = tempfile::tempdir().expect("scratch dir");
        let required = TABLE
            .iter()
            .filter(|spec| spec.secret && spec.default.is_none() && !spec.optional)
            .map(|spec| spec.key);
        for key in required.chain(["provider_github_client_secret"]) {
            std::fs::write(dir.path().join(key), "sample-secret\n").expect("write secret file");
        }
        let mut sources = ConfigSources {
            secrets_dir: dir.path().to_path_buf(),
            environment: Environment::Test,
            ..ConfigSources::default()
        };
        let pairs = [
            ("SUNNYCLOUD_PUBLIC_URL", "https://sunnycloud.test"),
            ("SUNNYCLOUD_GITHUB_CLIENT_ID", "gh-client"),
        ];
        for (key, value) in pairs.iter().chain(extra) {
            sources.env.insert((*key).to_owned(), (*value).to_owned());
        }
        let loaded = load::<ApiSettings>(&sources)
            .unwrap_or_else(|error| panic!("the settings do not load: {error}"));
        (dir, loaded)
    }

    #[test]
    fn a_key_added_to_the_table_is_refused_when_unset_and_built_in_when_set() {
        // Arrange
        let (_dir, without_issuer) = settings(&[]);
        let (_dir_set, with_issuer) = settings(&[("SUNNYCLOUD_OIDC_ISSUER", "https://idp.test")]);

        // Act
        let (built_now, missing_now) = read_providers(&PROVIDERS[..1], &without_issuer);
        let (built_without, missing_without) = read_providers(GITHUB_WITH_ISSUER, &without_issuer);
        let (built_with, missing_with) = read_providers(GITHUB_WITH_ISSUER, &with_issuer);

        // Assert: the unextended table builds GitHub whole; the extended one refuses it for the unset key and
        // builds it, with the key's value, once it is set.
        assert_eq!((built_now.len(), missing_now), (1, Vec::new()));
        assert_eq!(
            (built_without.len(), missing_without),
            (0, vec!["oidc_issuer"])
        );
        assert_eq!(missing_with, Vec::<&str>::new());
        assert_eq!(
            built_with.first().and_then(|p| p.issuer.as_deref()),
            Some("https://idp.test")
        );
    }

    #[test]
    fn sign_ins_are_checked_for_google_alone_unless_the_operator_says_otherwise() {
        // Arrange
        let (_dir, settings) = settings(&[]);
        let mut config = IdentityConfig::from_settings(&settings);
        let google = "https://accounts.google.com";
        let providers = [
            ("oidc", google),
            ("oidc", "https://login.example.org"),
            ("github", google),
        ]
        .map(|(kind, issuer)| ProviderConfig {
            kind: kind.to_owned(),
            issuer: Some(issuer.to_owned()),
            ..config.providers[0].clone()
        });

        // Act
        let checked = [None, Some(true), Some(false)].map(|setting| {
            config.oidc_sign_in_check = setting;
            providers
                .each_ref()
                .map(|one| config.checks_sign_ins_of(one))
        });

        // Assert
        assert_eq!(
            config.sign_in_check_interval,
            Duration::from_secs(6 * 60 * 60)
        );
        assert_eq!(
            checked,
            [
                [true, false, false],
                [true, true, false],
                [false, false, false]
            ]
        );
    }
}
