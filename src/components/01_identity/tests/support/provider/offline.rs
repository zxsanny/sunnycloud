//! Offline access of the in-process provider, for the Google Drive import (AZ-4722): a code grant whose
//! authorization URL asked for `access_type=offline` also answers a refresh token; the token endpoint redeems it
//! (`grant_type=refresh_token`) or answers `invalid_grant`; `/revoke` records the token and forgets it.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::mini_http::{Request, Response, url_form};
use super::{Behaviour, FakeProvider, Grant, Inner, Shared};

fn issue(inner: &mut Inner, subject: &str) -> String {
    inner.counter += 1;
    let token = format!("1//refresh-{}-{subject}", inner.counter);
    inner
        .refresh_tokens
        .insert(token.clone(), subject.to_owned());
    token
}

pub(super) fn add_offline_fields(
    inner: &mut Inner,
    body: &mut Value,
    grant: &Grant,
    behaviour: &Behaviour,
) {
    if grant.offline {
        body["refresh_token"] = json!(issue(inner, &grant.subject));
    }
    if let Some(scope) = &behaviour.granted_scope {
        body["scope"] = json!(scope);
    }
}

fn redeem(inner: &mut Inner, form: &HashMap<String, String>, behaviour: &Behaviour) -> Response {
    let presented = form.get("refresh_token").cloned().unwrap_or_default();
    let Some(subject) = inner.refresh_tokens.get(&presented).cloned() else {
        return Response::json(400, &json!({"error": "invalid_grant"}));
    };
    inner.counter += 1;
    let access_token = format!("ya29.access-{}-{subject}", inner.counter);
    let mut body =
        json!({"access_token": access_token, "token_type": "Bearer", "expires_in": 3599});
    if behaviour.rotate_refresh_tokens {
        inner.refresh_tokens.remove(&presented);
        body["refresh_token"] = json!(issue(inner, &subject));
    }
    Response::json(200, &body)
}

impl Shared {
    pub(super) async fn refresh(
        &self,
        form: &HashMap<String, String>,
        behaviour: &Behaviour,
    ) -> Response {
        if let Some(gate) = &behaviour.refresh_gate {
            gate.acquire().await.expect("the gate stays open").forget();
        }
        if let Some((status, code)) = behaviour.refresh_error {
            return Response::json(status, &json!({"error": code}));
        }
        redeem(&mut self.lock(), form, behaviour)
    }

    pub(super) fn revoke(&self, request: &Request, behaviour: &Behaviour) -> Response {
        let form = url_form(&request.body);
        let token = form.get("token").cloned().unwrap_or_default();
        let mut inner = self.lock();
        inner.revocations.push(token.clone());
        if let Some(status) = behaviour.revoke_status {
            return Response::json(status, &json!({"error": "unavailable"}));
        }
        inner.refresh_tokens.remove(&token);
        Response::json(200, &json!({}))
    }
}

impl FakeProvider {
    /// The `token` of every `/revoke` request so far, in order.
    pub fn revocations(&self) -> Vec<String> {
        self.lock().revocations.clone()
    }

    /// The refresh tokens the provider still accepts.
    pub fn live_refresh_tokens(&self) -> Vec<String> {
        self.lock().refresh_tokens.keys().cloned().collect()
    }

    /// The person removes the app's access in their Google account: every refresh token stops working.
    pub fn forget_refresh_tokens(&self) {
        self.lock().refresh_tokens.clear();
    }

    /// The person is removed at the provider: only their refresh tokens stop working.
    pub fn forget_refresh_tokens_of(&self, subject: &str) {
        self.lock().refresh_tokens.retain(|_, of| of != subject);
    }
}
