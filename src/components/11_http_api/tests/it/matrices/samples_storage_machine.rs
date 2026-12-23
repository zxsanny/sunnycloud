//! Mode S case data of the lent computer operations of people and administrators (AZ-4742). The computer's own have
//! none: the matrices only send them a credential that is no computer's, which is refused before any port.

use contracts::*;
use sc_clock::Timestamp;
use sc_ids::{RawToken, TokenKind};
use uuid::Uuid;

use crate::harness::Script;

const WHEN: Timestamp = Timestamp::from_unix_micros(1_793_956_272_123_456);

pub fn machine() -> StorageMachineView {
    StorageMachineView {
        id: Uuid::from_u128(0x5E),
        account_id: Uuid::from_u128(0xA1),
        name: "nas".to_owned(),
        state: StorageMachineState::Joined,
        added_at: WHEN,
        joined_at: Some(WHEN),
        removed_at: None,
        last_contact_at: Some(WHEN),
        needs_new_join: false,
        space: Some(LentSpace {
            limit: 1000,
            used: 100,
            free: 900,
        }),
        copies: LentTally {
            files: 3,
            proven_files: 2,
            proven_bytes: 80,
            giving_back: 1,
        },
    }
}

/// Scripts the success of the port calls of `owner`; `false` when `owner` is none of these operations.
pub fn prepare(script: &Script, owner: &str) -> bool {
    match owner {
        "StorageLending::add" => script.push(
            "StorageLending::add",
            Ok::<_, LendingError>(AddedStorageMachine {
                id: Uuid::from_u128(0x5E),
                join_code: RawToken::from_presented(
                    TokenKind::StorageMachineJoinCode,
                    "sc_smj_join".to_owned(),
                ),
                join_code_expires_at: WHEN,
            }),
        ),
        "StorageLending::own" => script.push(
            "StorageLending::own",
            Ok::<_, LendingError>(OwnLending {
                may_lend: true,
                machines: vec![machine()],
            }),
        ),
        "StorageLending::remove_own" => {
            script.push("StorageLending::remove_own", Ok::<(), LendingError>(()))
        }
        "StorageLending::all" => {
            script.push(
                "StorageLending::all",
                Ok::<_, LendingError>(vec![machine()]),
            );
            script.push(
                "StorageLending::pool",
                Ok::<_, LendingError>(LentPool {
                    added_bytes: 500,
                    moved_files: 1,
                    moved_bytes: 80,
                }),
            );
            script.push(
                "StorageLending::allowed",
                Ok::<_, LendingError>(vec![Uuid::from_u128(0xA1)]),
            );
            script.push(
                "LentEraseStop::stopped_at",
                Ok::<_, EraseStopError>(Some(WHEN)),
            );
        }
        "StorageLending::remove" => {
            script.push("StorageLending::remove", Ok::<(), LendingError>(()))
        }
        "StorageLending::allow" => script.push("StorageLending::allow", Ok::<(), LendingError>(())),
        "LentEraseStop::release" => {
            script.push("LentEraseStop::release", Ok::<(), EraseStopError>(()))
        }
        _ => return false,
    }
    true
}
