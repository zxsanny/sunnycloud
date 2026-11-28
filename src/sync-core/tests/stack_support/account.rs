//! Accounts made the way users get them: the first admin signs in with the setup token, the test user with an
//! invite of that admin, both through the mock identity provider; a desktop device token is the RFC 8628 grant
//! approved by the user's browser session (as `tests/consumer/stackkit.py` `device_token`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use reqwest::header::{COOKIE, HeaderMap, LOCATION, SET_COOKIE};
use reqwest::{Method, redirect};
use sc_config::Secret;
use serde_json::{Value, json};
use sync_core::{Credential, CredentialProvider, CredentialUnavailable, PersistFailed};

use super::case::{ACCESS_SENTINEL, REFRESH_SENTINEL};
use super::ctl::Ctl;
use super::{StackEnv, edge_tls};

/// A web client of the stack: cookies kept by name, redirects not followed.
pub struct Browser {
    http: reqwest::Client,
    base: String,
    cookies: Mutex<BTreeMap<String, String>>,
}

pub struct Answer {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Answer {
    /// The JSON body; `null` for an empty one (204). A body that is not JSON fails the case with its text.
    pub fn json(&self) -> Value {
        if self.body.is_empty() {
            return Value::Null;
        }
        serde_json::from_slice(&self.body).unwrap_or_else(|error| {
            panic!(
                "answer {} is not JSON ({error}): {}",
                self.status,
                String::from_utf8_lossy(&self.body)
            )
        })
    }
}

impl Browser {
    pub fn new(env: &StackEnv) -> Self {
        let http = reqwest::Client::builder()
            .tls_backend_preconfigured(edge_tls(&env.root_ca, &[b"h2", b"http/1.1"]))
            .redirect(redirect::Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("browser HTTP client");
        Self {
            http,
            base: env.base_url.clone(),
            cookies: Mutex::new(BTreeMap::new()),
        }
    }

    fn cookie_header(&self) -> String {
        self.cookies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn keep_cookies(&self, headers: &HeaderMap) {
        let mut jar = self.cookies.lock().unwrap_or_else(PoisonError::into_inner);
        for value in headers.get_all(SET_COOKIE) {
            let text = String::from_utf8_lossy(value.as_bytes());
            let pair = text.split(';').next().unwrap_or_default();
            if let Some((name, value)) = pair.split_once('=') {
                jar.insert(name.trim().to_owned(), value.trim().to_owned());
            }
        }
    }

    /// One request to an absolute URL; cookies go to the stack's origin only. Writes carry the public origin
    /// (a cookie-authenticated write proves its origin).
    pub async fn send(&self, method: Method, url: &str, body: Option<&Value>) -> Answer {
        let mut request = self.http.request(method.clone(), url);
        if url.starts_with(&self.base) {
            let cookies = self.cookie_header();
            if !cookies.is_empty() {
                request = request.header(COOKIE, cookies);
            }
            if method != Method::GET {
                request = request.header("origin", self.base.clone());
            }
        }
        if let Some(body) = body {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        let answer = request
            .send()
            .await
            .unwrap_or_else(|error| panic!("{method} {url}: {error}"));
        let status = answer.status().as_u16();
        let headers = answer.headers().clone();
        self.keep_cookies(&headers);
        let body = answer
            .bytes()
            .await
            .unwrap_or_else(|error| panic!("{method} {url} body: {error}"));
        Answer {
            status,
            headers,
            body,
        }
    }

    pub async fn api(&self, method: Method, path: &str, body: Option<&Value>) -> Answer {
        let url = format!("{}{path}", self.base);
        self.send(method, &url, body).await
    }

    /// `api` that must answer one of `expected`; returns the JSON body.
    pub async fn ok(
        &self,
        expected: &[u16],
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Value {
        let answer = self.api(method.clone(), path, body).await;
        assert!(
            expected.contains(&answer.status),
            "{method} {path}: {} {}",
            answer.status,
            String::from_utf8_lossy(&answer.body)
        );
        answer.json()
    }

    /// The whole sign-in as `subject` of the mock identity provider, with a setup or an invite token.
    pub async fn sign_in(
        &self,
        env: &StackEnv,
        subject: &str,
        setup: Option<&str>,
        invite: Option<&str>,
    ) {
        let mut begin = json!({"provider": "oidc", "return_to": "/", "client_kind": "web"});
        if let Some(token) = setup {
            begin["setup_token"] = Value::from(token);
        }
        if let Some(token) = invite {
            begin["invite_token"] = Value::from(token);
        }
        let started = self
            .ok(
                &[201],
                Method::POST,
                "/api/v1/auth/login-attempts",
                Some(&begin),
            )
            .await;
        let authorization = started["authorization_url"]
            .as_str()
            .expect("login-attempts answers an authorization_url");
        assert!(
            authorization.starts_with(&env.idp_url),
            "the provider is the mock at {}: {authorization}",
            env.idp_url
        );
        let separator = if authorization.contains('?') {
            '&'
        } else {
            '?'
        };
        let consent = self
            .send(
                Method::GET,
                &format!("{authorization}{separator}login_hint={subject}"),
                None,
            )
            .await;
        assert_eq!(
            consent.status, 302,
            "the identity provider answered {}",
            consent.status
        );
        let callback = location(&consent);
        let landed = self.send(Method::GET, &callback, None).await;
        assert_eq!(
            landed.status, 302,
            "the callback answered {}",
            landed.status
        );
        let target = location(&landed);
        assert!(
            !target.contains("error="),
            "sign-in of {subject} refused: {target}"
        );
    }

    /// A desktop device token for the signed-in account: the grant requested anonymously, approved by this
    /// browser, then redeemed.
    pub async fn device_token(&self, env: &StackEnv, device_name: &str) -> String {
        let anonymous = Browser::new(env);
        let grant = anonymous
            .ok(
                &[200],
                Method::POST,
                "/api/v1/device-grants",
                Some(&json!({"device_name": device_name, "platform": "linux"})),
            )
            .await;
        let user_code = grant["user_code"].as_str().expect("grant has a user_code");
        let lookup = self
            .ok(
                &[200],
                Method::GET,
                &format!(
                    "/api/v1/device-grants?user_code={}",
                    query_escape(user_code)
                ),
                None,
            )
            .await;
        let grant_id = lookup["grant_id"].as_str().expect("lookup has a grant_id");
        self.ok(
            &[204],
            Method::PATCH,
            &format!("/api/v1/device-grants/{grant_id}"),
            Some(&json!({"decision": "approve"})),
        )
        .await;
        let token = anonymous
            .ok(
                &[200],
                Method::POST,
                "/api/v1/device-tokens",
                Some(&json!({"device_code": grant["device_code"]})),
            )
            .await;
        token["access_token"]
            .as_str()
            .expect("device-tokens answers an access_token")
            .to_owned()
    }
}

fn location(answer: &Answer) -> String {
    answer
        .headers
        .get(LOCATION)
        .and_then(|value| value.to_str().ok())
        .expect("a redirect carries Location")
        .to_owned()
}

fn query_escape(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The test user of one case: a newcomer by invite on a fresh install, signed in in `user`.
pub struct Account {
    pub user: Browser,
}

impl Account {
    pub async fn device_token(&self, env: &StackEnv, device_name: &str) -> String {
        self.user.device_token(env, device_name).await
    }
}

/// The golden snapshot restored (group `X`: every case starts from a reset stack), the first admin signed in
/// with a new setup token, and `subject` signed in with the admin's invite.
pub async fn fresh_account(env: &StackEnv, ctl: &Ctl, subject: &str) -> Account {
    ctl.restore_golden().await;
    let setup = ctl.operator_token(&["admin", "setup-token"]).await;
    let admin = Browser::new(env);
    admin.sign_in(env, "alice", Some(&setup), None).await;
    let invite = admin
        .ok(
            &[200, 201],
            Method::POST,
            "/api/v1/admin/invites",
            Some(&json!({"note": format!("sync-core suite {subject}")})),
        )
        .await;
    let invite = invite["token"]
        .as_str()
        .expect("an invite carries its token");
    let user = Browser::new(env);
    user.sign_in(env, subject, None, Some(invite)).await;
    Account { user }
}

/// A desktop device token: no refresh token, so a 401 is `Unauthorized` at once.
pub struct DeviceToken(Secret<String>);

impl DeviceToken {
    pub fn new(token: &str) -> Arc<Self> {
        Arc::new(Self(Secret::new(token.to_owned())))
    }
}

impl CredentialProvider for DeviceToken {
    fn bearer(&self) -> Result<Credential, CredentialUnavailable> {
        Ok(Credential {
            access: self.0.clone(),
            refresh: None,
        })
    }

    fn on_rotated(
        &self,
        _access: Secret<String>,
        _refresh: Secret<String>,
    ) -> Result<(), PersistFailed> {
        Err(PersistFailed)
    }
}

/// The sentinel tokens of ST-13-2 as a mobile session: `ACC-SENTINEL` the access token, `REF-SENTINEL` the
/// refresh token. The server refuses both.
pub struct SentinelToken;

impl SentinelToken {
    pub fn session() -> Arc<Self> {
        Arc::new(Self)
    }
}

impl CredentialProvider for SentinelToken {
    fn bearer(&self) -> Result<Credential, CredentialUnavailable> {
        Ok(Credential {
            access: Secret::new(ACCESS_SENTINEL.to_owned()),
            refresh: Some(Secret::new(REFRESH_SENTINEL.to_owned())),
        })
    }

    fn on_rotated(
        &self,
        _access: Secret<String>,
        _refresh: Secret<String>,
    ) -> Result<(), PersistFailed> {
        Ok(())
    }
}
