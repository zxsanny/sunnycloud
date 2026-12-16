use std::time::Duration;

use axum::body::Bytes;
use sc_ids::BLOCK_SIZE;
use serde_json::{Value, json};

use crate::registry::BodyClass;

/// The `/api/vN` families this build serves.
const API_VERSIONS: [&str; 1] = ["v1"];

/// The `ServerInfo` value built by 12 from the typed config and served at `GET /api/v1/server-info`
/// (`server_info.md`). `block_size`, `small_file_max` and `api_versions` are protocol constants of this
/// build, not inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    /// Config key `max_lanes`.
    pub max_lanes: u64,
    /// Config key `batch_max_entries`.
    pub batch_max_entries: u64,
    /// Config key `max_staged`.
    pub max_staged_per_account: u64,
    /// Config key `longpoll_wait_max`; served in whole seconds, rounded down.
    pub longpoll_max_wait: Duration,
    /// The configured minimum as written (one semver, or `family=semver,...`).
    pub min_client_version: String,
    /// Config key `share_default_ttl`; served in whole seconds, rounded down.
    pub share_default_ttl: Duration,
    /// Config key `share_max_ttl`; served in whole seconds, rounded down.
    pub share_max_ttl: Duration,
    /// Config key `max_vault_file_bytes`.
    pub max_vault_file_bytes: u64,
    /// The version of this build (the image's `VERSION`): a release `MAJOR.MINOR.PATCH` or a non-release value
    /// such as `0.0.0-ci`, served as is.
    pub version: String,
}

impl ServerInfo {
    fn block_size() -> u64 {
        u64::try_from(BLOCK_SIZE).unwrap_or(u64::MAX)
    }

    fn small_file_max() -> u64 {
        BodyClass::Staged.limit_bytes()
    }

    /// The JSON body of the route: the eight required fields of the contract, the two share limits, the
    /// vault file limit and the build version.
    pub(crate) fn to_body(&self) -> Bytes {
        let value = json!({
            "block_size": Self::block_size(),
            "max_lanes": self.max_lanes,
            "small_file_max": Self::small_file_max(),
            "batch_max_entries": self.batch_max_entries,
            "max_staged_per_account": self.max_staged_per_account,
            "longpoll_max_wait": self.longpoll_max_wait.as_secs(),
            "min_client_version": self.min_client_version,
            "api_versions": API_VERSIONS,
            "share_default_ttl": self.share_default_ttl.as_secs(),
            "share_max_ttl": self.share_max_ttl.as_secs(),
            "max_vault_file_bytes": self.max_vault_file_bytes,
            "version": self.version,
        });
        Bytes::from(value.to_string().into_bytes())
    }

    /// The `ServerInfo` schema of the OpenAPI components.
    pub(crate) fn schema() -> Value {
        json!({
            "type": "object",
            "required": [
                "block_size", "max_lanes", "small_file_max", "batch_max_entries",
                "max_staged_per_account", "longpoll_max_wait", "min_client_version", "api_versions"
            ],
            "properties": {
                "block_size": {
                    "type": "integer",
                    "const": Self::block_size(),
                    "description": "Bytes; a protocol constant of /api/v1."
                },
                "max_lanes": {"type": "integer", "minimum": 0},
                "small_file_max": {
                    "type": "integer",
                    "const": Self::small_file_max(),
                    "description": "Bytes; the staged-upload cap."
                },
                "batch_max_entries": {"type": "integer", "minimum": 0},
                "max_staged_per_account": {"type": "integer", "minimum": 0},
                "longpoll_max_wait": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "Seconds."
                },
                "min_client_version": {
                    "type": "string",
                    "description": "One MAJOR.MINOR.PATCH for every client family, or family=version,... per family."
                },
                "api_versions": {"type": "array", "items": {"type": "string"}},
                "share_default_ttl": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "Seconds; the lifetime a share link gets when the owner names none. Optional for clients."
                },
                "share_max_ttl": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "Seconds; the longest lifetime a share link may have. Optional for clients."
                },
                "max_vault_file_bytes": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "Bytes of content, before encryption; the largest file a vault takes. Optional for clients."
                },
                "version": {
                    "type": "string",
                    "description": "The server build: a release MAJOR.MINOR.PATCH, or a non-release value such as 0.0.0-ci or dev. Optional for clients."
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> ServerInfo {
        ServerInfo {
            max_lanes: 3,
            batch_max_entries: 250,
            max_staged_per_account: 7,
            longpoll_max_wait: Duration::from_secs(20),
            min_client_version: "1.2.0".to_owned(),
            share_default_ttl: Duration::from_secs(604_800),
            share_max_ttl: Duration::from_secs(31_536_000),
            max_vault_file_bytes: 5_000,
            version: "1.2.3".to_owned(),
        }
    }

    #[test]
    fn the_body_has_exactly_the_twelve_fields_with_the_configured_values() {
        // Arrange
        let info = info();

        // Act
        let body: Value = serde_json::from_slice(&info.to_body()).expect("json body");

        // Assert
        assert_eq!(
            body,
            json!({
                "block_size": 2_097_152,
                "max_lanes": 3,
                "small_file_max": 2_097_152,
                "batch_max_entries": 250,
                "max_staged_per_account": 7,
                "longpoll_max_wait": 20,
                "min_client_version": "1.2.0",
                "api_versions": ["v1"],
                "share_default_ttl": 604_800,
                "share_max_ttl": 31_536_000,
                "max_vault_file_bytes": 5_000,
                "version": "1.2.3",
            })
        );
    }

    #[test]
    fn a_sub_second_remainder_of_the_wait_is_not_advertised() {
        // Arrange
        let info = ServerInfo {
            longpoll_max_wait: Duration::from_millis(20_900),
            ..info()
        };

        // Act
        let body: Value = serde_json::from_slice(&info.to_body()).expect("json body");

        // Assert
        assert_eq!(body["longpoll_max_wait"], 20);
    }

    #[test]
    fn a_sub_second_remainder_of_a_share_limit_is_not_advertised() {
        // Arrange
        let info = ServerInfo {
            share_default_ttl: Duration::from_millis(60_900),
            share_max_ttl: Duration::from_millis(120_900),
            ..info()
        };

        // Act
        let body: Value = serde_json::from_slice(&info.to_body()).expect("json body");

        // Assert
        assert_eq!(body["share_default_ttl"], 60);
        assert_eq!(body["share_max_ttl"], 120);
    }

    #[test]
    fn the_schema_requires_the_eight_fields_and_describes_the_four_optional_ones() {
        // Arrange
        let schema = ServerInfo::schema();

        // Act
        let required = schema["required"].as_array().map(Vec::len);
        let described = schema["properties"].as_object().map(|map| map.len());

        // Assert
        assert_eq!(required, Some(8));
        assert_eq!(described, Some(12));
    }
}
