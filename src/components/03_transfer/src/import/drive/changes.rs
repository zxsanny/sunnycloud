//! Drive's change list for "Keep in sync" (AZ-4724, contract `google_drive_import.md` rule 8): the token the list is
//! read from (`changes/startPageToken`) and the changes since a token, page by page (`changes`). The last page
//! carries the token the next read starts from. Read-only, through the client of `super::google`.

use contracts::DriveAccessToken;
use serde::Deserialize;

use super::google::{
    File, GoogleDrive, GoogleError, MAX_JSON_BYTES, PAGE_SIZE, read_limited, shape, unexpected,
};
use super::listing::DriveItem;

const CHANGE_FIELDS: &str = "nextPageToken,newStartPageToken,changes(fileId,removed,file(id,name,mimeType,\
                             parents,size,md5Checksum,modifiedTime,ownedByMe,trashed,capabilities/canDownload))";

/// One change of the person's Drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriveChange {
    /// The item with this id is in the trash or no longer reachable by the person.
    Gone(String),
    /// The item as it is now.
    Now(DriveItem),
}

/// A page of the change list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePage {
    pub changes: Vec<DriveChange>,
    pub next: NextChanges,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextChanges {
    /// More changes, on the page of this token.
    Page(String),
    /// The end of the list: the next read starts from this token.
    End(String),
}

impl GoogleDrive {
    pub(super) async fn read_start_token(
        &self,
        token: &DriveAccessToken,
    ) -> Result<String, GoogleError> {
        let mut url = self.at(&["changes", "startPageToken"])?;
        url.query_pairs_mut()
            .append_pair("fields", "startPageToken");
        let body = read_limited(self.send(url, token, true).await?, MAX_JSON_BYTES).await?;
        let start: StartToken = serde_json::from_slice(&body).map_err(|error| shape(&error))?;
        Ok(start.start_page_token)
    }

    pub(super) async fn read_changes(
        &self,
        token: &DriveAccessToken,
        page: &str,
    ) -> Result<ChangePage, GoogleError> {
        let mut url = self.at(&["changes"])?;
        url.query_pairs_mut()
            .append_pair("pageToken", page)
            .append_pair("pageSize", PAGE_SIZE)
            .append_pair("spaces", "drive")
            .append_pair("includeRemoved", "true")
            .append_pair("fields", CHANGE_FIELDS);
        let body = read_limited(self.send(url, token, true).await?, MAX_JSON_BYTES).await?;
        let page: Changes = serde_json::from_slice(&body).map_err(|error| shape(&error))?;
        page_of(page)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartToken {
    start_page_token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Changes {
    #[serde(default)]
    changes: Vec<Change>,
    next_page_token: Option<String>,
    new_start_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    file_id: Option<String>,
    #[serde(default)]
    removed: bool,
    file: Option<File>,
}

/// A change with neither a file nor `removed` (a shared drive's own change) says nothing about the person's files.
fn page_of(page: Changes) -> Result<ChangePage, GoogleError> {
    let changes = page
        .changes
        .into_iter()
        .filter_map(
            |change| match (change.removed, change.file, change.file_id) {
                (false, Some(file), _) if file.trashed => {
                    Some(DriveChange::Gone(DriveItem::from(file).id))
                }
                (false, Some(file), _) => Some(DriveChange::Now(DriveItem::from(file))),
                (true, _, Some(id)) => Some(DriveChange::Gone(id)),
                _ => None,
            },
        )
        .collect();
    let next = match (page.next_page_token, page.new_start_page_token) {
        (Some(next), _) => NextChanges::Page(next),
        (None, Some(start)) => NextChanges::End(start),
        (None, None) => return Err(unexpected("a change page with no token to go on from")),
    };
    Ok(ChangePage { changes, next })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_reads_new_trashed_and_removed_items_and_its_end() {
        // Arrange
        let body = br#"{"newStartPageToken":"42","changes":[
            {"fileId":"a","removed":false,"file":{"id":"a","name":"A.txt","mimeType":"text/plain","parents":["p"],
             "size":"3","md5Checksum":"m","modifiedTime":"2026-12-20T10:00:00Z"}},
            {"fileId":"b","removed":false,"file":{"id":"b","name":"B","mimeType":"text/plain","trashed":true}},
            {"fileId":"c","removed":true},
            {"removed":false}
        ]}"#;
        let page: Changes = serde_json::from_slice(body).expect("the test page parses");

        // Act
        let page = page_of(page).expect("a page with its token");

        // Assert
        assert_eq!(page.next, NextChanges::End("42".to_owned()));
        assert_eq!(page.changes.len(), 3);
        let DriveChange::Now(item) = &page.changes[0] else {
            panic!("the first change is the file as it is now");
        };
        assert_eq!(
            (item.id.as_str(), item.parent.as_deref(), item.size),
            ("a", Some("p"), Some(3))
        );
        assert_eq!(page.changes[1], DriveChange::Gone("b".to_owned()));
        assert_eq!(page.changes[2], DriveChange::Gone("c".to_owned()));
    }

    #[test]
    fn an_answer_of_another_shape_is_told_by_its_place_never_by_what_it_holds() {
        // Arrange
        let body = br#"{"changes":[{"fileId":"a","file":"Divorce papers.pdf"}]}"#;

        // Act
        let read = serde_json::from_slice::<Changes>(body).map_err(|error| shape(&error));

        // Assert
        let Err(GoogleError::Unexpected(fault)) = read else {
            panic!("a file that is a text is another shape");
        };
        assert!(fault.to_string().contains("line 1 column"), "{fault}");
        assert!(!fault.to_string().contains("Divorce"), "{fault}");
    }

    #[test]
    fn a_page_with_no_token_is_an_answer_the_server_does_not_read() {
        // Arrange
        let page: Changes = serde_json::from_slice(br#"{"changes":[]}"#).expect("parses");

        // Act
        let read = page_of(page);

        // Assert
        assert!(matches!(read, Err(GoogleError::Unexpected(_))));
    }
}
