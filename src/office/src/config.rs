use std::path::PathBuf;

use sc_config::{ConfigError, ConfigSources, KeyProblem, OfficeSettings, Reason, load};

#[derive(Debug, Clone)]
pub struct OfficeConfig {
    pub socket: PathBuf,
    /// The group that may connect; the server is in it.
    pub gid: Option<u32>,
}

impl OfficeConfig {
    pub fn load(sources: &ConfigSources) -> Result<Self, ConfigError> {
        let settings = load::<OfficeSettings>(sources)?;
        let missing = || {
            ConfigError::Invalid(vec![KeyProblem::new(
                "office_socket",
                Reason::MissingRequired,
            )])
        };
        Ok(OfficeConfig {
            socket: settings
                .office_socket
                .as_ref()
                .map(PathBuf::from)
                .ok_or_else(missing)?,
            // The table's range is that of a u32.
            gid: settings.office_gid.and_then(|gid| u32::try_from(gid).ok()),
        })
    }
}
