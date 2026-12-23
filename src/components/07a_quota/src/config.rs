use sc_config::{KeyProblem, Reason, Settings};

/// The largest limit a quota may carry (2^53 bytes), for an account limit and for the installation default.
pub const MAX_LIMIT_BYTES: i64 = 1 << 53;

/// The quota section of the key table, typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaConfig {
    /// Limit of an account whose `limit_bytes` is NULL; `None` lets such accounts share the free space of the blob
    /// volume. Saturates at `i64::MAX`, which `validate` refuses.
    pub default_quota_bytes: Option<i64>,
    /// The own limit written for an account that signed itself up without an invite (AZ-4709). Saturates as
    /// `default_quota_bytes`.
    pub sign_up_quota_bytes: i64,
}

impl QuotaConfig {
    pub fn from_settings(settings: &Settings) -> Self {
        QuotaConfig {
            default_quota_bytes: settings
                .default_quota
                .as_ref()
                .map(|size| i64::try_from(size.bytes()).unwrap_or(i64::MAX)),
            sign_up_quota_bytes: i64::try_from(settings.sign_up_quota.bytes()).unwrap_or(i64::MAX),
        }
    }

    /// Start validation: every problem, each naming its key.
    pub fn validate(&self) -> Vec<KeyProblem> {
        [
            ("default_quota", self.default_quota_bytes),
            ("sign_up_quota", Some(self.sign_up_quota_bytes)),
        ]
        .into_iter()
        .filter(|(_, bytes)| bytes.is_some_and(|bytes| !(0..=MAX_LIMIT_BYTES).contains(&bytes)))
        .map(|(key, _)| {
            KeyProblem::new(
                key,
                Reason::OutOfRange {
                    min: "0B".to_owned(),
                    max: "8192TiB".to_owned(),
                },
            )
        })
        .collect()
    }
}
