//! The rotation gate at the main server's start (D11): the configured current master key may be used only when
//! every data server that holds keys confirmed it, or the admin overrode the gate for it. 12's start calls
//! [`check_current_key`] with the loaded current key id (wiring: AZ-4521).

use std::fmt;

use contracts::{Fault, KeyDelivery, KeyDeliveryError};
use thiserror::Error;
use uuid::Uuid;

/// The operator command that overrides the gate for one key id (added by AZ-4521).
pub const OVERRIDE_COMMAND: &str = "sunnycloud admin key-gate-override --key-id";

#[derive(Debug, Error)]
pub enum RotationGateError {
    /// Data servers that hold keys have not confirmed `key_id`; the server does not start with it as current.
    #[error("{0}")]
    Missing(MissingKey),
    #[error("rotation gate could not be read")]
    Unexpected(#[source] Fault),
}

/// The refusal: the key id, the data servers lacking it and the command that overrides the gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingKey {
    pub key_id: i16,
    pub missing: Vec<Uuid>,
}

impl fmt::Display for MissingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "master key {} cannot become current: data servers ",
            self.key_id
        )?;
        for (index, id) in self.missing.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{id}")?;
        }
        write!(
            f,
            " have not confirmed it; let them fetch their key bundle, or override with `{OVERRIDE_COMMAND} {}` \
             (their files under this key then wait for it)",
            self.key_id
        )
    }
}

/// `Ok` when `current_key_id` may be current: no data server lacks it, or the gate was overridden for it.
pub async fn check_current_key(
    delivery: &dyn KeyDelivery,
    current_key_id: i16,
) -> Result<(), RotationGateError> {
    let gate = delivery
        .gate(current_key_id)
        .await
        .map_err(|error| match error {
            KeyDeliveryError::Unexpected(fault) => RotationGateError::Unexpected(fault),
            other => RotationGateError::Unexpected(Box::new(other)),
        })?;
    if gate.may_become_current() {
        Ok(())
    } else {
        Err(RotationGateError::Missing(MissingKey {
            key_id: current_key_id,
            missing: gate.missing,
        }))
    }
}

#[cfg(test)]
mod tests {
    use contracts::{Actor, Confirmed, KeyGate, SealedBundle, async_trait};

    use super::*;

    struct FixedGate(KeyGate);

    #[async_trait]
    impl KeyDelivery for FixedGate {
        async fn sealed_bundle(&self, _: Uuid) -> Result<SealedBundle, KeyDeliveryError> {
            Err(KeyDeliveryError::NotFound)
        }

        async fn confirm(&self, _: Uuid, _: i64, _: &[i16]) -> Result<Confirmed, KeyDeliveryError> {
            Err(KeyDeliveryError::NotFound)
        }

        async fn gate(&self, _: i16) -> Result<KeyGate, KeyDeliveryError> {
            Ok(self.0.clone())
        }

        async fn newest_gate(&self) -> Result<KeyGate, KeyDeliveryError> {
            Ok(self.0.clone())
        }

        async fn override_gate(&self, _: &Actor, _: i16) -> Result<KeyGate, KeyDeliveryError> {
            Err(KeyDeliveryError::Forbidden)
        }
    }

    #[tokio::test]
    async fn the_check_names_every_missing_server_and_the_override_command() {
        // Arrange
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let refusing = FixedGate(KeyGate {
            key_id: 3,
            missing: vec![a, b],
            overridden: false,
        });
        let overridden = FixedGate(KeyGate {
            key_id: 3,
            missing: vec![a],
            overridden: true,
        });

        // Act
        let refused = check_current_key(&refusing, 3).await;
        let passed = check_current_key(&overridden, 3).await;

        // Assert
        let Err(RotationGateError::Missing(missing)) = refused else {
            panic!("the gate did not refuse: {refused:?}");
        };
        assert_eq!(missing.missing, vec![a, b]);
        let text = missing.to_string();
        assert!(
            text.contains(&a.to_string()) && text.contains(&b.to_string()),
            "{text}"
        );
        assert!(text.contains(&format!("{OVERRIDE_COMMAND} 3")), "{text}");
        assert!(passed.is_ok());
    }
}
