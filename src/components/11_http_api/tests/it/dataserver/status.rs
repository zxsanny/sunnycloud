//! The status routes (AZ-4520): a data server's report reaches the board under the id of its token, never one from the
//! body; a malformed report is 400 and reaches no port; the admin's whole-site status carries ids, counts, alarms with
//! their start and advice, and never a file name. A user is refused (AC-7): the gate matrices cover every class.

use contracts::{ActiveAlarm, AlarmCode, CopyStatusItem, StatusBoardError};
use sc_clock::Timestamp;
use serde_json::json;

use super::support::{DATA_SERVER_ID, Stack};
use crate::auth::support::{ADMIN_TOKEN, MEMBER_TOKEN};

const REPORT: &str = "/api/v1/data-server/status-report";
const STATUSES: &str = "/api/v1/admin/data-server-statuses";
/// 2026-11-05T12:00:00Z.
const WHEN: Timestamp = Timestamp::from_unix_micros(1_793_880_000_000_000);

fn alarm() -> ActiveAlarm {
    ActiveAlarm {
        code: AlarmCode::DamagedCopy,
        since: WHEN,
        count: 2,
    }
}

#[tokio::test]
async fn a_report_reaches_the_board_under_the_tokens_data_server_and_unknown_codes_are_passed_over()
{
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "DataServerStatusBoard::report",
        Ok::<(), StatusBoardError>(()),
    );
    let body = json!({
        "files_missing": 3, "bytes_missing": 300, "waiting_for_key": 0, "database_lag_seconds": null,
        "space_used": 10, "space_limit": null, "as_of": "2026-11-05T12:00:00Z", "release": "1.4.0",
        "alarms": [
            {"code": "damaged_copy", "since": "2026-11-05T12:00:00Z", "count": 2},
            {"code": "a_code_of_a_newer_release", "since": "2026-11-05T12:00:00Z", "count": 1}
        ]
    });

    // Act
    let reply = stack
        .as_data_server("PUT", REPORT, &[], body.to_string().as_bytes())
        .await;

    // Assert
    assert_eq!(reply.status, 204);
    let expected = CopyStatusItem {
        data_server_id: DATA_SERVER_ID,
        files_missing: Some(3),
        bytes_missing: Some(300),
        waiting_for_key: Some(0),
        database_lag_seconds: None,
        space_used: Some(10),
        space_limit: None,
        last_contact_at: None,
        as_of: Some(WHEN),
        release: Some("1.4.0".to_owned()),
        alarms: vec![alarm()],
    };
    assert_eq!(
        stack.log(),
        [format!(
            "DataServerStatusBoard::report ({DATA_SERVER_ID}, {expected:?})"
        )]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_malformed_report_is_400_and_reaches_no_port() {
    // Arrange
    let stack = Stack::start().await;
    let bodies = [
        json!({"alarms": [], "data_server_id": DATA_SERVER_ID}),
        json!({"files_missing": -1, "alarms": []}),
        json!({"files_missing": 1}),
        json!({"alarms": [{"code": "space_full", "since": "yesterday", "count": 1}]}),
    ];

    // Act
    let mut statuses = Vec::new();
    for body in bodies {
        let reply = stack
            .as_data_server("PUT", REPORT, &[], body.to_string().as_bytes())
            .await;
        statuses.push(reply.status);
    }

    // Assert
    assert_eq!(statuses, [400, 400, 400, 400]);
    assert!(stack.ports_untouched(), "{:?}", stack.log());
    stack.stop().await;
}

#[tokio::test]
async fn the_admin_sees_each_data_server_with_its_figures_and_alarms_and_a_user_is_refused() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "DataServerStatusBoard::site",
        Ok::<_, StatusBoardError>(vec![CopyStatusItem {
            data_server_id: DATA_SERVER_ID,
            files_missing: Some(3),
            bytes_missing: Some(300),
            waiting_for_key: Some(1),
            database_lag_seconds: Some(4),
            space_used: Some(10),
            space_limit: Some(100),
            last_contact_at: Some(WHEN),
            as_of: Some(WHEN),
            release: Some("1.4.0".to_owned()),
            alarms: vec![alarm()],
        }]),
    );

    // Act
    let reply = stack.as_token(ADMIN_TOKEN, "GET", STATUSES, &[], b"").await;
    let refused = stack
        .as_token(MEMBER_TOKEN, "GET", STATUSES, &[], b"")
        .await;

    // Assert
    assert_eq!(reply.status, 200);
    assert_eq!(
        reply.json(),
        json!({"items": [{
            "data_server_id": DATA_SERVER_ID,
            "files_missing": 3, "bytes_missing": 300, "waiting_for_key": 1, "database_lag_seconds": 4,
            "space_used": 10, "space_limit": 100,
            "last_contact_at": "2026-11-05T12:00:00.000000Z", "as_of": "2026-11-05T12:00:00.000000Z", "release": "1.4.0",
            "alarms": [{
                "code": "damaged_copy", "since": "2026-11-05T12:00:00.000000Z", "count": 2,
                "advice": AlarmCode::DamagedCopy.advice()
            }]
        }]})
    );
    assert_eq!(refused.status, 403);
    assert_eq!(
        stack.log().len(),
        1,
        "only the admin's call reached the port"
    );
    stack.stop().await;
}
