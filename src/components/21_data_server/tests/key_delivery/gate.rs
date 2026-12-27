//! AC-3 and AC-4: the rotation gate counts only enrolled data servers that confirmed keys at least once; the
//! admin's override lets the key pass, is audited with ids only and may be repeated; a non-admin changes nothing.
//! The newest gate reads the newest key id of the main server's loaded ring, also one no data server confirmed yet
//! (cumulative review of batches 167 to 170).

use contracts::{Actor, KeyDelivery, KeyDeliveryError, Principal, PrincipalKind, Role};
use sunnycloud_data_server::{RotationGateError, check_current_key};
use uuid::Uuid;

use crate::key_delivery::support::{EPOCH, Env, KEY_ONE, KEY_TWO};

const PUBLIC: [u8; 1216] = [7; 1216];
const OVERRIDE_ROWS: &str = "SELECT count(*) FROM audit_log WHERE event = 'admin_action' \
     AND detail->>'action' = 'data_server_key_gate_override' AND (detail->>'master_key_id')::int = 2";

fn actor(kind: PrincipalKind, role: Role) -> Actor {
    Actor::Admin(Principal {
        account_id: Uuid::new_v4(),
        kind,
        session_or_device_id: Uuid::new_v4(),
        role,
        label: String::new(),
    })
}

#[tokio::test]
async fn with_no_data_server_the_gate_passes_and_nothing_changes() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);

    // Act
    let gate = delivery.gate(2).await.expect("gate");
    let check = check_current_key(&delivery, 2).await;

    // Assert
    assert!(gate.missing.is_empty() && !gate.overridden && gate.may_become_current());
    assert!(check.is_ok(), "{check:?}");
    for table in ["data_servers", "data_server_key_overrides", "audit_log"] {
        assert_eq!(
            env.count(&format!("SELECT count(*) FROM {table}")).await,
            0,
            "{table}"
        );
    }
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn only_a_confirmed_enrolled_server_lacking_the_key_holds_the_gate() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let lacking = env.data_server_row("enrolled", &PUBLIC, &[1]).await;
    env.data_server_row("enrolled", &PUBLIC, &[1, 2]).await;
    env.data_server_row("enrolled", &PUBLIC, &[]).await;
    env.data_server_row("revoked", &PUBLIC, &[1]).await;
    env.data_server_row("waiting_for_join", &PUBLIC, &[]).await;

    // Act
    let gate = delivery.gate(2).await.expect("gate");
    let check = check_current_key(&delivery, 2).await;
    let held_key = check_current_key(&delivery, 1).await;

    // Assert
    assert_eq!(
        (gate.missing.clone(), gate.overridden),
        (vec![lacking], false)
    );
    let Err(RotationGateError::Missing(missing)) = check else {
        panic!("the start check did not refuse: {check:?}");
    };
    assert_eq!(missing.missing, vec![lacking]);
    assert!(missing.to_string().contains(&lacking.to_string()));
    assert!(held_key.is_ok(), "{held_key:?}");
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn a_non_admin_cannot_override_and_nothing_changes() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    env.data_server_row("enrolled", &PUBLIC, &[1]).await;
    let actors = [
        actor(PrincipalKind::Session, Role::User),
        actor(PrincipalKind::Device, Role::Admin),
    ];

    // Act
    let mut outcomes = Vec::new();
    for actor in &actors {
        outcomes.push(matches!(
            delivery.override_gate(actor, 2).await,
            Err(KeyDeliveryError::Forbidden)
        ));
    }

    // Assert
    assert_eq!(outcomes, vec![true, true]);
    assert_eq!(
        env.count("SELECT count(*) FROM data_server_key_overrides")
            .await,
        0
    );
    assert_eq!(env.count("SELECT count(*) FROM audit_log").await, 0);
    assert!(check_current_key(&delivery, 2).await.is_err());
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn the_admin_override_lets_the_key_pass_is_audited_and_repeatable() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let lacking = env.data_server_row("enrolled", &PUBLIC, &[1]).await;
    let admin = actor(PrincipalKind::Session, Role::Admin);

    // Act
    let first = delivery.override_gate(&admin, 2).await;
    let again = delivery.override_gate(&Actor::Operator, 2).await;
    let check = check_current_key(&delivery, 2).await;
    let other_key = check_current_key(&delivery, 3).await;

    // Assert
    let first = first.expect("admin override");
    assert_eq!((first.missing, first.overridden), (vec![lacking], true));
    assert!(again.expect("repeat override").overridden);
    assert!(check.is_ok(), "{check:?}");
    assert!(other_key.is_err(), "the override is per key id");
    assert_eq!(
        env.count("SELECT count(*) FROM data_server_key_overrides")
            .await,
        1
    );
    assert_eq!(
        env.count(OVERRIDE_ROWS).await,
        2,
        "each override is audited"
    );
    let Actor::Admin(principal) = &admin else {
        unreachable!("built as an admin");
    };
    let by_admin = format!(
        "SELECT count(*) FROM data_server_key_overrides WHERE overridden_by = '{}'",
        principal.account_id
    );
    assert_eq!(env.count(&by_admin).await, 1, "the first override is kept");
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn after_a_restore_a_server_enrolled_before_it_no_longer_holds_the_gate() {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE]).await);
    let before_restore = env.data_server_row("enrolled", &PUBLIC, &[1]).await;
    let no_epoch = env.data_server_row("enrolled", &PUBLIC, &[1]).await;
    env.db
        .admin_exec(&format!(
            "UPDATE data_servers SET epoch_at_enrol = NULL WHERE id = '{no_epoch}'"
        ))
        .await;
    env.epoch.restore();
    let after_restore = env.data_server_row("enrolled", &PUBLIC, &[1]).await;
    env.db
        .admin_exec(&format!(
            "UPDATE data_servers SET epoch_at_enrol = {} WHERE id = '{after_restore}'",
            EPOCH + 1
        ))
        .await;

    // Act
    let gate = delivery.gate(2).await.expect("gate");
    let overridden = delivery
        .override_gate(&Actor::Operator, 3)
        .await
        .expect("override");

    // Assert
    assert_eq!(gate.missing, vec![after_restore]);
    assert!(!gate.missing.contains(&before_restore));
    assert_eq!(overridden.missing, vec![after_restore]);
    drop(delivery);
    env.finish().await;
}

#[tokio::test]
async fn the_newest_gate_names_the_servers_missing_the_newest_key_of_the_main_ring_although_none_confirmed_it()
 {
    // Arrange
    let env = Env::new().await;
    let delivery = env.delivery(env.main_keyring("main", &[&KEY_ONE, &KEY_TWO]).await);
    let garage = env.data_server_row("enrolled", &PUBLIC, &[1]).await;
    let office = env.data_server_row("enrolled", &PUBLIC, &[1]).await;
    let only_key = env.delivery(env.main_keyring("single", &[&KEY_ONE]).await);

    // Act
    let newest = delivery.newest_gate().await.expect("newest gate");
    let current = only_key
        .newest_gate()
        .await
        .expect("newest gate of one key");

    // Assert
    let mut both = vec![garage, office];
    both.sort_unstable();
    assert_eq!(
        (newest.key_id, newest.missing, newest.overridden),
        (2, both, false)
    );
    assert_eq!((current.key_id, current.missing), (1, Vec::new()));
    drop((delivery, only_key));
    env.finish().await;
}
