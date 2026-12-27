//! AC-1 and AC-5: a join code works once and for 15 minutes, only hashes are stored, and codes of data servers and of
//! lent computers are never taken for each other.

use std::time::Duration;

use contracts::{LendingError, StorageLending, StorageMachineState};
use sc_ids::{TokenKind, new_token, sha256_token};

use crate::lending::support::{Env, Lending};

#[tokio::test]
async fn a_code_joins_one_computer_once_and_only_hashes_are_stored() {
    // Arrange
    let env = Env::new().await;
    let lending = Lending::new(&env);
    let person = lending.person(&env, false).await;
    let added = lending.port.add(&person, " nas ").await.expect("add");
    let code = added.join_code.expose();

    // Act
    let (first, second) = tokio::join!(lending.port.join(code), lending.port.join(code));

    // Assert
    let (won, lost): (Vec<_>, Vec<_>) = [first, second].into_iter().partition(Result::is_ok);
    assert_eq!((won.len(), lost.len()), (1, 1));
    assert!(matches!(lost[0], Err(LendingError::JoinRefused)));
    let joined = won.into_iter().next().expect("one join").expect("joined");
    assert_eq!(joined.id, added.id);
    let hash: String = sha256_token(joined.token.expose())
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let stored = format!(
        "SELECT count(*) FROM storage_machines WHERE token_hash = '\\x{hash}' AND join_code_hash IS NULL"
    );
    assert_eq!(env.count(&stored).await, 1);
    let own = lending.port.own(&person).await.expect("own");
    assert_eq!(own.machines.len(), 1);
    assert_eq!(own.machines[0].name, "nas");
    assert_eq!(own.machines[0].state, StorageMachineState::Joined);
    drop(lending);
    env.finish().await;
}

#[tokio::test]
async fn expired_removed_foreign_and_ownerless_codes_get_one_answer_and_are_counted() {
    // Arrange
    let env = Env::new().await;
    let lending = Lending::new(&env);
    let person = lending.person(&env, false).await;
    let expired = lending.port.add(&person, "expired").await.expect("add");
    lending.clock.tick(Duration::from_secs(15 * 60));
    let removed = lending.port.add(&person, "removed").await.expect("add");
    lending
        .port
        .remove_own(&person, removed.id)
        .await
        .expect("remove");
    let disabled = lending.person(&env, false).await;
    let ownerless = lending.port.add(&disabled, "nas").await.expect("add");
    crate::lending::support::set_state(&env, disabled.account_id, "disabled").await;
    let data_server = new_token(TokenKind::DataServerJoinCode).expect("rng");
    let codes = [
        expired.join_code.expose(),
        removed.join_code.expose(),
        ownerless.join_code.expose(),
        data_server.expose(),
        "",
    ];

    // Act
    let mut results = Vec::new();
    for code in codes {
        results.push(lending.port.join(code).await);
    }

    // Assert
    for result in &results {
        assert!(
            matches!(result, Err(LendingError::JoinRefused)),
            "{result:?}"
        );
    }
    assert_eq!(lending.metrics.join_refusals(), 5);
    let joined = "SELECT count(*) FROM storage_machines WHERE state = 'joined'";
    assert_eq!(env.count(joined).await, 0);
    drop(lending);
    env.finish().await;
}
