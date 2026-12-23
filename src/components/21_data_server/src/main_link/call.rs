//! One call to the main server with this data server's token: the current token first, then (for a body that can be
//! sent again) the previous one on 401 or 403, as the token rotation of `DataServerCredentials` asks. A rotated
//! token in the answer is kept; the previous token is dropped once the current one is accepted. Every answer updates
//! the last contact and the main server's clock as its `Date` header gives it.

use std::time::SystemTime;

use reqwest::header::{AUTHORIZATION, DATE};
use reqwest::{Method, Response, StatusCode};
use sc_observability::log_warn;
use serde_json::Value;

use super::MainLink;
use crate::copy::LinkError;
use crate::credential::presented;
use crate::fault;

/// The answer header of a rotated token (11's `ROTATED_TOKEN_HEADER`).
const ROTATED_TOKEN_HEADER: &str = "sunnycloud-rotated-token";

pub(super) enum Payload {
    Empty,
    Json(Value),
    /// Sent once: a refusal is not retried with the other token.
    Stream(reqwest::Body),
}

impl MainLink {
    /// The answer of a call the main server accepted (any status but 401 and 403; the caller reads it).
    pub(super) async fn call(
        &self,
        method: Method,
        path: &str,
        range: Option<String>,
        payload: Payload,
    ) -> Result<Response, LinkError> {
        let (_, tokens) = self
            .credentials
            .enrolment()
            .await
            .map_err(|error| LinkError::Unexpected(fault::caused("token not read", None, error)))?
            .ok_or(LinkError::Refused)?;
        let mut payload = Some(payload);
        for (index, token) in tokens.iter().enumerate().take(2) {
            let body = match payload.take() {
                Some(Payload::Json(value)) => {
                    payload = Some(Payload::Json(value.clone()));
                    Some(reqwest::Body::from(value.to_string()))
                }
                Some(Payload::Empty) => {
                    payload = Some(Payload::Empty);
                    None
                }
                Some(Payload::Stream(stream)) => Some(stream),
                None => break,
            };
            let url = self.base.join(path).map_err(|_| {
                LinkError::Unexpected(fault::event("main server path not joined", None))
            })?;
            let mut request = self
                .client
                .request(method.clone(), url)
                .header(AUTHORIZATION, format!("Bearer {}", token.expose()));
            if let Some(range) = &range {
                request = request.header(reqwest::header::RANGE, range);
            }
            if let Some(body) = body {
                request = request
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .body(body);
            }
            let answer = request.send().await.map_err(transport)?;
            self.saw(&answer);
            if matches!(
                answer.status(),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) {
                if index == 0 && payload.is_some() && tokens.len() > 1 {
                    continue;
                }
                return Err(LinkError::Refused);
            }
            self.accepted(&answer, index, token, tokens.len() > 1).await;
            return Ok(answer);
        }
        Err(LinkError::Refused)
    }

    /// Keeps a rotated token, and drops the previous one when the current one was accepted.
    async fn accepted(
        &self,
        answer: &Response,
        index: usize,
        token: &sc_ids::RawToken,
        previous_held: bool,
    ) {
        if let Some(rotated) = answer
            .headers()
            .get(ROTATED_TOKEN_HEADER)
            .and_then(|value| value.to_str().ok())
        {
            match self
                .credentials
                .keep_rotated(&presented(rotated.to_owned()))
                .await
            {
                Ok(()) => {}
                Err(error) => log_warn!(
                    "rotated data server token not kept",
                    err_code = "token_not_kept",
                    err = &error
                ),
            }
            return;
        }
        if index == 0
            && previous_held
            && let Err(error) = self.credentials.rotation_accepted(token).await
        {
            log_warn!(
                "previous data server token not dropped",
                err_code = "token_not_dropped",
                err = &error
            );
        }
    }

    /// The last contact, and the main server's clock against this one.
    fn saw(&self, answer: &Response) {
        let now = self.clock.now_utc();
        self.contact
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .replace(now);
        let main = answer
            .headers()
            .get(DATE)
            .and_then(|value| value.to_str().ok())
            .and_then(|text| httpdate::parse_http_date(text).ok());
        if let Some(main) = main {
            let main_micros = main
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |since| {
                    i64::try_from(since.as_micros()).unwrap_or(i64::MAX)
                });
            let skew = (main_micros - now.as_unix_micros()).unsigned_abs();
            self.skew
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .replace(skew);
        }
    }
}

/// A failed send: unreachable (connection, timeout), else unexpected.
pub(crate) fn transport(error: reqwest::Error) -> LinkError {
    if error.is_connect() || error.is_timeout() || error.is_request() {
        LinkError::Unreachable
    } else {
        LinkError::Unexpected(fault::caused(
            "main server call failed",
            None,
            error.without_url(),
        ))
    }
}

/// An answer that is not a success.
pub(crate) fn refused(status: StatusCode) -> LinkError {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => LinkError::Refused,
        StatusCode::NOT_FOUND => LinkError::NotAvailable,
        StatusCode::PRECONDITION_FAILED => LinkError::NotEligible,
        StatusCode::RANGE_NOT_SATISFIABLE => LinkError::RangeNotSatisfiable,
        StatusCode::BAD_GATEWAY
        | StatusCode::SERVICE_UNAVAILABLE
        | StatusCode::GATEWAY_TIMEOUT
        | StatusCode::TOO_MANY_REQUESTS => LinkError::Unreachable,
        _ => LinkError::Unexpected(fault::event(
            "main server answered an unexpected status",
            None,
        )),
    }
}
