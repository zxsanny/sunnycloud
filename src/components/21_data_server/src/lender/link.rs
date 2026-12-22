//! The lending computer's calls to the main server, each started here with the computer's own token.

use std::time::Duration;

use contracts::{
    ByteRange, ByteStream, CopyAnswer, LentFile, LentSpace, LentWork, PieceOutcome, async_trait,
};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, RANGE};
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode, Url};
use sc_ids::{RawToken, TokenKind};
use serde_json::{Value, json};
use uuid::Uuid;

use super::wire;
use crate::copy::LinkError;
use crate::fault;
use crate::https::{self, AddressError, Limits};
use crate::main_link::call::{refused, transport};
use crate::main_link::{bounded, malformed, piece, read_json, success};

const JOINS: &str = "/api/v1/storage-machine-joins";
const LIMITS: Limits = Limits {
    connect: Duration::from_secs(10),
    read: Duration::from_secs(60),
    total: None,
};

/// The main server as the lending computer sees it.
#[async_trait]
pub trait LenderLink: Send + Sync {
    async fn work(&self, space: LentSpace) -> Result<LentWork, LinkError>;
    /// At most 64 MiB of the stored bytes of a file this computer was told to fetch.
    async fn open(&self, blob_id: Uuid, range: ByteRange) -> Result<ByteStream, LinkError>;
    async fn held(&self, files: &[LentFile]) -> Result<(), LinkError>;
    async fn lost(&self, blob_ids: &[Uuid]) -> Result<(), LinkError>;
    async fn answer(&self, answers: &[CopyAnswer]) -> Result<(), LinkError>;
    async fn erased(&self, blob_ids: &[Uuid]) -> Result<(), LinkError>;
    async fn erased_everything(&self) -> Result<(), LinkError>;
    /// One piece of a copy the main server asked back.
    async fn offer(
        &self,
        file: LentFile,
        offset: u64,
        body: ByteStream,
    ) -> Result<PieceOutcome, LinkError>;
}

pub struct HttpLenderLink {
    client: Client,
    base: Url,
    token: RawToken,
}

impl HttpLenderLink {
    /// Exchanges the one-time code for this computer's token; `Refused` for a code that is unknown, used or too old.
    pub async fn join(server: &str, join_code: &str) -> Result<String, JoinError> {
        let url = https::checked(server)?
            .join(JOINS)
            .map_err(|_| AddressError::Invalid)?;
        let answer = https::client(LIMITS)?
            .post(url)
            .header(CONTENT_TYPE, "application/json")
            .body(json!({"join_code": join_code}).to_string())
            .send()
            .await
            .map_err(transport)?;
        Ok(wire::joined(&read_json(answer).await?).ok_or_else(malformed)?)
    }

    pub fn new(server: &str, token: String) -> Result<HttpLenderLink, AddressError> {
        Ok(HttpLenderLink {
            client: https::client(LIMITS)?,
            base: https::checked(server)?,
            token: RawToken::from_presented(TokenKind::StorageMachineToken, token),
        })
    }

    fn request(&self, method: Method, path: &str) -> Result<RequestBuilder, LinkError> {
        let url = self
            .base
            .join(&format!("/api/v1/storage-machine/{path}"))
            .map_err(|_| {
                LinkError::Unexpected(fault::event("main server path not joined", None))
            })?;
        let bearer = format!("Bearer {}", self.token.expose());
        Ok(self
            .client
            .request(method, url)
            .header(AUTHORIZATION, bearer))
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        range: Option<ByteRange>,
        body: Option<Value>,
    ) -> Result<Response, LinkError> {
        let mut request = self.request(method, path)?;
        if let Some(range) = range {
            request = request.header(RANGE, format!("bytes={}-{}", range.start, range.end));
        }
        if let Some(body) = body {
            request = request
                .header(CONTENT_TYPE, "application/json")
                .body(body.to_string());
        }
        request.send().await.map_err(transport)
    }

    async fn report(&self, path: &str, body: Value) -> Result<(), LinkError> {
        let answer = self.call(Method::POST, path, None, Some(body)).await?;
        success(answer.status())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum JoinError {
    #[error("the server's address")]
    Address(#[from] AddressError),
    #[error("the join")]
    Link(#[from] LinkError),
}

#[async_trait]
impl LenderLink for HttpLenderLink {
    async fn work(&self, space: LentSpace) -> Result<LentWork, LinkError> {
        let body = Some(wire::space(space));
        let answer = self.call(Method::POST, "work-orders", None, body).await?;
        wire::work(&read_json(answer).await?).ok_or_else(malformed)
    }

    async fn open(&self, blob_id: Uuid, range: ByteRange) -> Result<ByteStream, LinkError> {
        let path = format!("stored-blobs/{blob_id}");
        let answer = self.call(Method::GET, &path, Some(range), None).await?;
        match answer.status() {
            StatusCode::PARTIAL_CONTENT => Ok(bounded(answer, range.end - range.start + 1)),
            status if status.is_success() => Err(malformed()),
            status => Err(refused(status)),
        }
    }

    async fn held(&self, files: &[LentFile]) -> Result<(), LinkError> {
        self.report("held-copies", wire::files(files)).await
    }

    async fn lost(&self, blob_ids: &[Uuid]) -> Result<(), LinkError> {
        self.report("lost-copies", wire::ids(blob_ids)).await
    }

    async fn answer(&self, answers: &[CopyAnswer]) -> Result<(), LinkError> {
        self.report("answers", wire::answers(answers)).await
    }

    async fn erased(&self, blob_ids: &[Uuid]) -> Result<(), LinkError> {
        self.report("erased-copies", wire::ids(blob_ids)).await
    }

    async fn erased_everything(&self) -> Result<(), LinkError> {
        self.report("full-erasures", json!({})).await
    }

    async fn offer(
        &self,
        file: LentFile,
        offset: u64,
        body: ByteStream,
    ) -> Result<PieceOutcome, LinkError> {
        let LentFile {
            blob_id,
            stored_len,
        } = file;
        let path = format!("repair-offers/{blob_id}/pieces/{offset}?stored_len={stored_len}");
        let request = self.request(Method::PUT, &path)?;
        let body = reqwest::Body::wrap_stream(body);
        let answer = request.body(body).send().await.map_err(transport)?;
        piece(&read_json(answer).await?).ok_or_else(malformed)
    }
}
