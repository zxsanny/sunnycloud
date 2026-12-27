//! Drive API v3 for the Google Drive import (AZ-4723): the id of "My Drive", the listing, a file's content, a
//! Google type's export and the change list (AZ-4724, `super::changes`). Read-only: no call writes to Google Drive. One reqwest client with rustls and the platform
//! verifier (as 01 and sync-core), HTTPS only, no redirect followed, no proxy; every URL is Google's API base with
//! the file id as one encoded path segment. [`DriveSource`] lets the job run against a test double.

use sc_observability::log_warn;
use std::sync::Arc;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use contracts::{ByteStream, DriveAccessToken, Fault, StreamError, async_trait};
use futures_util::stream;
use reqwest::{Client, Response, StatusCode, Url, redirect};
use rustls::ClientConfig;
use rustls::crypto::aws_lc_rs;
use rustls_platform_verifier::Verifier;
use sc_clock::{Timestamp, parse_rfc3339};
use serde::Deserialize;
use thiserror::Error;

use super::changes::ChangePage;
use super::listing::{DriveItem, Export, FOLDER};

const API_BASE: &str = "https://www.googleapis.com/drive/v3/";
const LIST_FIELDS: &str = "nextPageToken,files(id,name,mimeType,parents,size,md5Checksum,modifiedTime,ownedByMe,\
                           capabilities/canDownload)";
pub(super) const PAGE_SIZE: &str = "1000";
/// The picker shows at most this many pages of one folder's subfolders (10,000 folders).
const MAX_FOLDER_PAGES: usize = 10;
/// Google refuses exports above 10 MB; an answer larger than this is not held in memory.
const MAX_EXPORT_BYTES: usize = 11 * 1024 * 1024;
/// Listing pages and error answers are far smaller.
pub(super) const MAX_JSON_BYTES: usize = 8 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// No read of a download may stall longer than this; a whole download has no deadline.
const READ_TIMEOUT: Duration = Duration::from_secs(120);
/// A listing page, the root and an export.
const CALL_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Error)]
pub enum GoogleError {
    /// The access token is no longer accepted: ask 01 for a new one.
    #[error("google refused the access token")]
    Unauthorized,
    /// The file is no longer in the person's Drive.
    #[error("the file is gone from google drive")]
    NotFound,
    /// Google will not give this file; the text is the reason shown to the person.
    #[error("google refused the file: {0}")]
    Refused(String),
    /// Too many requests, a server error, or the network: try again later.
    #[error("google unavailable")]
    Unavailable(#[source] Fault),
    #[error("unexpected answer from google")]
    Unexpected(#[source] Fault),
}

#[derive(Debug, Error)]
pub enum SetupError {
    /// The platform store (or `SSL_CERT_FILE` / `SSL_CERT_DIR`) gave no usable CA.
    #[error("the api container trusts no CA ({0})")]
    NoTrust(rustls::Error),
    #[error("tls setup failed")]
    Tls(#[from] rustls::Error),
    #[error("http client setup failed")]
    Client(#[from] reqwest::Error),
}

/// The calls of the job to Google Drive; public so that tests can hand the job a Google of their own
/// ([`super::DriveImportJob::new`]).
#[async_trait]
pub trait DriveSource: Send + Sync {
    /// The id of the person's "My Drive".
    async fn root_id(&self, token: &DriveAccessToken) -> Result<String, GoogleError>;

    /// One page of the person's files that are not in the trash, and the token of the next page.
    async fn list_page(
        &self,
        token: &DriveAccessToken,
        page: Option<&str>,
    ) -> Result<(Vec<DriveItem>, Option<String>), GoogleError>;

    /// The folders directly inside `parent` that are not in the trash, every page (AZ-4731). `parent` is a checked
    /// Drive id or `root`.
    async fn child_folders(
        &self,
        token: &DriveAccessToken,
        parent: &str,
    ) -> Result<Vec<DriveItem>, GoogleError>;

    /// The content of a file that is not a Google type.
    async fn media(&self, token: &DriveAccessToken, id: &str) -> Result<ByteStream, GoogleError>;

    /// A Google type exported to `export`'s format.
    async fn export(
        &self,
        token: &DriveAccessToken,
        id: &str,
        export: Export,
    ) -> Result<Bytes, GoogleError>;

    /// The token the person's change list is read from, as the Drive stands now (AZ-4724).
    async fn start_token(&self, token: &DriveAccessToken) -> Result<String, GoogleError>;

    /// One page of the person's change list from the token `page`.
    async fn changes(
        &self,
        token: &DriveAccessToken,
        page: &str,
    ) -> Result<ChangePage, GoogleError>;
}

pub(crate) struct GoogleDrive {
    client: Client,
    base: Url,
}

impl GoogleDrive {
    /// Building opens no socket.
    pub(crate) fn new() -> Result<Arc<Self>, SetupError> {
        let provider = Arc::new(aws_lc_rs::default_provider());
        let verifier = Verifier::new(Arc::clone(&provider)).map_err(SetupError::NoTrust)?;
        // `dangerous()` is rustls's name for installing any verifier; this one is the platform verifier.
        let mut tls = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        tls.alpn_protocols = vec![b"http/1.1".to_vec()];
        let client = Client::builder()
            .tls_backend_preconfigured(tls)
            .https_only(true)
            .http1_only()
            .redirect(redirect::Policy::none())
            .no_proxy()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()?;
        let base = Url::parse(API_BASE).map_err(|_| {
            SetupError::Tls(rustls::Error::General("the Drive API base".to_owned()))
        })?;
        Ok(Arc::new(GoogleDrive { client, base }))
    }

    /// The API base plus `segments`, each one encoded path segment.
    pub(super) fn at(&self, segments: &[&str]) -> Result<Url, GoogleError> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|()| unexpected("the Drive API base cannot hold a path"))?
            .pop_if_empty()
            .extend(segments);
        Ok(url)
    }

    /// `files` or `files/<id>`, plus `tail` segments.
    fn url(&self, id: Option<&str>, tail: &[&str]) -> Result<Url, GoogleError> {
        let mut segments = vec!["files"];
        segments.extend(id);
        segments.extend(tail);
        self.at(&segments)
    }

    pub(super) async fn send(
        &self,
        url: Url,
        token: &DriveAccessToken,
        whole: bool,
    ) -> Result<Response, GoogleError> {
        let mut request = self.client.get(url).bearer_auth(token.0.as_str());
        if whole {
            request = request.timeout(CALL_TIMEOUT);
        }
        let response = request.send().await.map_err(network)?;
        if response.status().is_success() {
            return Ok(response);
        }
        Err(refusal(response).await)
    }
}

#[async_trait]
impl DriveSource for GoogleDrive {
    async fn root_id(&self, token: &DriveAccessToken) -> Result<String, GoogleError> {
        let mut url = self.url(Some("root"), &[])?;
        url.query_pairs_mut().append_pair("fields", "id");
        let body = read_limited(self.send(url, token, true).await?, MAX_JSON_BYTES).await?;
        let root: Root = serde_json::from_slice(&body).map_err(|error| shape(&error))?;
        Ok(root.id)
    }

    async fn list_page(
        &self,
        token: &DriveAccessToken,
        page: Option<&str>,
    ) -> Result<(Vec<DriveItem>, Option<String>), GoogleError> {
        let mut url = self.url(None, &[])?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("q", "trashed = false")
                .append_pair("spaces", "drive")
                .append_pair("pageSize", PAGE_SIZE)
                .append_pair("fields", LIST_FIELDS);
            if let Some(page) = page {
                query.append_pair("pageToken", page);
            }
        }
        let body = read_limited(self.send(url, token, true).await?, MAX_JSON_BYTES).await?;
        let page: Page = serde_json::from_slice(&body).map_err(|error| shape(&error))?;
        let items = page.files.into_iter().map(DriveItem::from).collect();
        Ok((items, page.next_page_token))
    }

    async fn child_folders(
        &self,
        token: &DriveAccessToken,
        parent: &str,
    ) -> Result<Vec<DriveItem>, GoogleError> {
        // `parent` is a checked id (`folders::is_drive_id`): it cannot close the quotes.
        let filter = format!("'{parent}' in parents and mimeType = '{FOLDER}' and trashed = false");
        let mut folders = Vec::new();
        let mut page: Option<String> = None;
        for _ in 0..MAX_FOLDER_PAGES {
            let mut url = self.url(None, &[])?;
            {
                let mut query = url.query_pairs_mut();
                query
                    .append_pair("q", &filter)
                    .append_pair("spaces", "drive")
                    .append_pair("pageSize", PAGE_SIZE)
                    .append_pair("fields", LIST_FIELDS);
                if let Some(page) = &page {
                    query.append_pair("pageToken", page);
                }
            }
            let body = read_limited(self.send(url, token, true).await?, MAX_JSON_BYTES).await?;
            let listed: Page = serde_json::from_slice(&body).map_err(|error| shape(&error))?;
            folders.extend(listed.files.into_iter().map(DriveItem::from));
            match listed.next_page_token {
                Some(next) => page = Some(next),
                None => return Ok(folders),
            }
        }
        log_warn!("google drive folder picker shows only the first folders of a very large folder");
        Ok(folders)
    }

    async fn media(&self, token: &DriveAccessToken, id: &str) -> Result<ByteStream, GoogleError> {
        let mut url = self.url(Some(id), &[])?;
        url.query_pairs_mut().append_pair("alt", "media");
        let response = self.send(url, token, false).await?;
        Ok(body_stream(response))
    }

    async fn export(
        &self,
        token: &DriveAccessToken,
        id: &str,
        export: Export,
    ) -> Result<Bytes, GoogleError> {
        let mut url = self.url(Some(id), &["export"])?;
        url.query_pairs_mut()
            .append_pair("mimeType", export.mime_type());
        let response = self.send(url, token, true).await?;
        match read_limited(response, MAX_EXPORT_BYTES).await {
            Err(GoogleError::Unexpected(_)) => Err(GoogleError::Refused(
                "too large for Google to export".to_owned(),
            )),
            other => other,
        }
    }

    async fn start_token(&self, token: &DriveAccessToken) -> Result<String, GoogleError> {
        self.read_start_token(token).await
    }

    async fn changes(
        &self,
        token: &DriveAccessToken,
        page: &str,
    ) -> Result<ChangePage, GoogleError> {
        self.read_changes(token, page).await
    }
}

#[derive(Deserialize)]
struct Root {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default)]
    files: Vec<File>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct File {
    id: String,
    name: String,
    mime_type: String,
    #[serde(default)]
    parents: Vec<String>,
    /// Drive sends 64-bit numbers as strings.
    size: Option<String>,
    md5_checksum: Option<String>,
    modified_time: Option<String>,
    #[serde(default)]
    owned_by_me: bool,
    capabilities: Option<Capabilities>,
    /// Asked in the change list only; the listing asks for files not in the trash.
    #[serde(default)]
    pub(super) trashed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    can_download: Option<bool>,
}

impl From<File> for DriveItem {
    fn from(file: File) -> Self {
        DriveItem {
            id: file.id,
            name: file.name,
            mime_type: file.mime_type,
            parent: file.parents.into_iter().next(),
            size: file.size.and_then(|size| size.parse().ok()),
            md5: file.md5_checksum,
            modified: file
                .modified_time
                .as_deref()
                .and_then(parse_rfc3339)
                .unwrap_or(Timestamp::from_unix_micros(0)),
            owned_by_me: file.owned_by_me,
            can_download: file
                .capabilities
                .and_then(|capabilities| capabilities.can_download)
                .unwrap_or(true),
        }
    }
}

#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    #[serde(default)]
    errors: Vec<ErrorItem>,
}

#[derive(Deserialize)]
struct ErrorItem {
    reason: Option<String>,
}

/// Google's answer to a failed call, by status and its first error reason.
async fn refusal(response: Response) -> GoogleError {
    let status = response.status();
    let reason = read_limited(response, 64 * 1024)
        .await
        .ok()
        .and_then(|body| serde_json::from_slice::<ErrorBody>(&body).ok())
        .and_then(|body| body.error.errors.into_iter().find_map(|item| item.reason));
    classify(status, reason.as_deref())
}

pub(crate) fn classify(status: StatusCode, reason: Option<&str>) -> GoogleError {
    match (status.as_u16(), reason) {
        (401, _) => GoogleError::Unauthorized,
        (404, _) => GoogleError::NotFound,
        (403, Some("rateLimitExceeded" | "userRateLimitExceeded" | "dailyLimitExceeded"))
        | (429 | 500..=599, _) => {
            GoogleError::Unavailable(format!("google answered {status}").into())
        }
        (403, Some("cannotDownloadFile" | "cannotCopyFile")) => {
            GoogleError::Refused("the owner does not allow downloads".to_owned())
        }
        (403, Some("exportSizeLimitExceeded")) => {
            GoogleError::Refused("too large for Google to export".to_owned())
        }
        (403, Some("cannotExportFile")) => {
            GoogleError::Refused("Google does not export this file".to_owned())
        }
        (403, _) => GoogleError::Refused("Google refused the download".to_owned()),
        (code, _) => GoogleError::Refused(format!("Google answered {code}")),
    }
}

/// The whole body, refused past `limit` bytes.
pub(super) async fn read_limited(
    mut response: Response,
    limit: usize,
) -> Result<Bytes, GoogleError> {
    let mut body = BytesMut::new();
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if body.len() + chunk.len() > limit {
            return Err(unexpected("an answer over its size limit"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body.freeze())
}

/// The body as chunks; a failed read ends the stream with the error.
fn body_stream(response: Response) -> ByteStream {
    Box::pin(stream::unfold(Some(response), |response| async move {
        let mut response = response?;
        match response.chunk().await {
            Ok(Some(chunk)) => Some((Ok(chunk), Some(response))),
            Ok(None) => None,
            Err(error) => Some((Err(StreamError::Source(Box::new(error))), None)),
        }
    }))
}

fn network(error: reqwest::Error) -> GoogleError {
    GoogleError::Unavailable(Box::new(error))
}

/// Where the answer has another shape, never what is there: serde quotes values, and those are the person's names.
pub(super) fn shape(error: &serde_json::Error) -> GoogleError {
    let (line, column) = (error.line(), error.column());
    unexpected(&format!("unreadable at line {line} column {column}"))
}

pub(super) fn unexpected(what: &str) -> GoogleError {
    GoogleError::Unexpected(format!("google drive: {what}").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_and_reasons_decide_what_the_job_does() {
        // Arrange
        let cases = [
            (401, None, "Unauthorized"),
            (404, None, "NotFound"),
            (429, None, "Unavailable"),
            (503, None, "Unavailable"),
            (403, Some("userRateLimitExceeded"), "Unavailable"),
            (403, Some("cannotDownloadFile"), "Refused"),
            (403, Some("exportSizeLimitExceeded"), "Refused"),
            (400, None, "Refused"),
        ];

        // Act
        let kinds: Vec<&str> = cases
            .iter()
            .map(|(status, reason, _)| {
                let status = StatusCode::from_u16(*status).expect("a status");
                match classify(status, *reason) {
                    GoogleError::Unauthorized => "Unauthorized",
                    GoogleError::NotFound => "NotFound",
                    GoogleError::Refused(_) => "Refused",
                    GoogleError::Unavailable(_) => "Unavailable",
                    GoogleError::Unexpected(_) => "Unexpected",
                }
            })
            .collect();

        // Assert
        let expected: Vec<&str> = cases.iter().map(|(_, _, kind)| *kind).collect();
        assert_eq!(kinds, expected);
    }

    #[test]
    fn a_listed_file_keeps_its_first_parent_size_and_download_permission() {
        // Arrange
        let json = r#"{"files":[{"id":"f1","name":"a.pdf","mimeType":"application/pdf","parents":["p1"],
            "size":"12345","md5Checksum":"abc","modifiedTime":"2026-12-19T12:00:00.000Z","ownedByMe":true,
            "capabilities":{"canDownload":false}}],"nextPageToken":"next"}"#;

        // Act
        let page: Page = serde_json::from_str(json).expect("a page");
        let item = DriveItem::from(page.files.into_iter().next().expect("one file"));

        // Assert
        assert_eq!(page.next_page_token.as_deref(), Some("next"));
        assert_eq!(item.parent.as_deref(), Some("p1"));
        assert_eq!(item.size, Some(12_345));
        assert_eq!(item.md5.as_deref(), Some("abc"));
        assert_eq!(
            item.modified,
            parse_rfc3339("2026-12-19T12:00:00Z").expect("a time")
        );
        assert!(item.owned_by_me);
        assert!(!item.can_download);
    }
}
