//! The Drive folder picker's route (AZ-4731): the parent is passed through (none for the top of My Drive), the
//! answer lists the folders in the port's order, a device token is refused, and the refusals keep their codes.

use contracts::{DriveFolderEntry, DriveImportError};
use serde_json::json;

use super::support::*;
use crate::auth::support::{DEVICE_TOKEN, MEMBER_ACCOUNT, MEMBER_SESSION};

const FOLDERS: &str = "/api/v1/imports/google-drive/folders";
const LIST: &str = "DriveImportService::folders";

fn entry(id: &str, name: &str) -> DriveFolderEntry {
    DriveFolderEntry {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

#[tokio::test]
async fn the_folders_of_a_parent_are_listed_and_no_parent_is_the_top_of_my_drive() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        LIST,
        Ok::<_, DriveImportError>(vec![entry("a1", "Photos"), entry("b2", "Taxes")]),
    );
    stack.script.push(
        LIST,
        Ok::<_, DriveImportError>(Vec::<DriveFolderEntry>::new()),
    );

    // Act
    let by_device = stack.with_token(DEVICE_TOKEN, "GET", FOLDERS, "").await;
    let top = stack.as_member("GET", FOLDERS, "").await;
    let inside = stack
        .as_member("GET", &format!("{FOLDERS}?parent=a1"), "")
        .await;

    // Assert
    assert_eq!(
        (by_device.status, top.status, inside.status),
        (403, 200, 200)
    );
    assert_eq!(
        top.json(),
        json!({"folders": [{"id": "a1", "name": "Photos"}, {"id": "b2", "name": "Taxes"}]})
    );
    assert_eq!(inside.json(), json!({"folders": []}));
    let member = format!("{MEMBER_ACCOUNT} {MEMBER_SESSION} Session");
    assert_eq!(
        stack.log(LIST),
        [
            format!("{LIST} {member} parent=-"),
            format!("{LIST} {member} parent=a1"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn the_refusals_of_the_picker_keep_their_codes() {
    // Arrange
    let stack = Stack::start().await;
    let refusals = [
        DriveImportError::FolderInvalid,
        DriveImportError::FolderNotFound,
        DriveImportError::FeatureOff,
        DriveImportError::ReconnectNeeded,
        DriveImportError::ProviderUnavailable,
    ];
    for refusal in refusals {
        stack
            .script
            .push(LIST, Err::<Vec<DriveFolderEntry>, _>(refusal));
    }

    // Act
    let mut answers = Vec::new();
    for _ in 0..5 {
        let answer = stack
            .as_member("GET", &format!("{FOLDERS}?parent=x"), "")
            .await;
        answers.push((answer.status, answer.json()["code"].clone()));
    }

    // Assert
    assert_eq!(
        answers,
        [
            (400, json!("invalid_request")),
            (404, json!("not_found")),
            (404, json!("feature_off")),
            (409, json!("reconnect_needed")),
            (503, json!("service_unavailable")),
        ]
    );
    stack.stop().await;
}
