//! Mode S case data of the admin data server operations (AZ-4516): the success each port answers when an admin's
//! request is allowed. The data server class operations have none: the matrices only ever send them a credential
//! that is no data server's, which is refused before any port.

use contracts::*;
use sc_clock::Timestamp;
use sc_ids::{RawToken, TokenKind};
use uuid::Uuid;

use crate::harness::Script;

const WHEN: Timestamp = Timestamp::from_unix_micros(1_793_956_272_123_456);

fn gate() -> KeyGate {
    KeyGate {
        key_id: 0,
        missing: vec![Uuid::from_u128(0xD5)],
        overridden: false,
    }
}

/// Scripts the success of the port call of `owner`; `false` when `owner` is no admin data server operation.
pub fn prepare(script: &Script, owner: &str) -> bool {
    match owner {
        "DataServerEnrolment::add" => script.push(
            "DataServerEnrolment::add",
            Ok::<_, EnrolmentError>(AddedDataServer {
                id: Uuid::from_u128(0xD5),
                join_code: RawToken::from_presented(
                    TokenKind::DataServerJoinCode,
                    "sc_dsj_join".to_owned(),
                ),
                join_code_expires_at: WHEN,
            }),
        ),
        "DataServerEnrolment::list" => script.push(
            "DataServerEnrolment::list",
            Ok::<_, EnrolmentError>(vec![DataServerView {
                id: Uuid::from_u128(0xD5),
                name: "garage".to_owned(),
                state: DataServerState::Enrolled,
                added_at: WHEN,
                enrolled_at: Some(WHEN),
                revoked_at: None,
                last_contact_at: None,
                bundle_version: Some(1),
                confirmed_key_ids: vec![0],
                needs_new_enrolment: false,
            }]),
        ),
        "DataServerEnrolment::rotate" => {
            script.push("DataServerEnrolment::rotate", Ok::<(), EnrolmentError>(()))
        }
        "DataServerEnrolment::revoke" => {
            script.push("DataServerEnrolment::revoke", Ok::<(), EnrolmentError>(()))
        }
        "KeyDelivery::gate" => script.push("KeyDelivery::gate", Ok::<_, KeyDeliveryError>(gate())),
        "KeyDelivery::newest_gate" => script.push(
            "KeyDelivery::newest_gate",
            Ok::<_, KeyDeliveryError>(gate()),
        ),
        "KeyDelivery::override_gate" => script.push(
            "KeyDelivery::override_gate",
            Ok::<_, KeyDeliveryError>(KeyGate {
                overridden: true,
                ..gate()
            }),
        ),
        "DataServerStatusBoard::site" => script.push(
            "DataServerStatusBoard::site",
            Ok::<_, StatusBoardError>(vec![CopyStatusItem {
                data_server_id: Uuid::from_u128(0xD5),
                files_missing: Some(3),
                bytes_missing: Some(30_000),
                waiting_for_key: Some(0),
                database_lag_seconds: Some(2),
                space_used: Some(1 << 30),
                space_limit: None,
                last_contact_at: Some(WHEN),
                as_of: Some(WHEN),
                release: Some("1.4.0".to_owned()),
                alarms: vec![ActiveAlarm {
                    code: AlarmCode::CopyBehind,
                    since: WHEN,
                    count: 3,
                }],
            }]),
        ),
        _ => return false,
    }
    true
}
