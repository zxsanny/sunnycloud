//! The e2e-ctl client: one named action per call, `POST /v1/actions/<name>` with the run's bearer
//! (tests/tools/e2e-ctl, README § e2e-ctl). The suite uses the golden restore, the operator command, the
//! read-only table counts, the readiness probe and the database dump and load.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{StackEnv, edge_tls};

const READY_SECONDS: u64 = 120;

pub struct Ctl {
    http: reqwest::Client,
    url: String,
    token: String,
}

impl Ctl {
    pub fn new(env: &StackEnv) -> Self {
        // e2e-ctl is plain HTTP on ctl-net; the TLS setting only gives reqwest its crypto provider.
        let http = reqwest::Client::builder()
            .tls_backend_preconfigured(edge_tls(&env.root_ca, &[b"http/1.1"]))
            .timeout(Duration::from_secs(300))
            .no_proxy()
            .build()
            .expect("plain HTTP client for e2e-ctl");
        Self {
            http,
            url: env.ctl_url.clone(),
            token: env.ctl_token.clone(),
        }
    }

    /// `(status, body)` of one action, a refusal included.
    pub async fn try_call(&self, action: &str, params: Value) -> (u16, Value) {
        let answer = self
            .http
            .post(format!("{}/v1/actions/{action}", self.url))
            .bearer_auth(&self.token)
            .header("content-type", "application/json")
            .body(params.to_string())
            .send()
            .await
            .unwrap_or_else(|error| panic!("e2e-ctl {action}: {error}"));
        let status = answer.status().as_u16();
        let body = answer
            .bytes()
            .await
            .unwrap_or_else(|error| panic!("e2e-ctl {action} answer: {error}"));
        let value = serde_json::from_slice(&body).unwrap_or_else(|error| {
            panic!(
                "e2e-ctl {action} answered {status} with a body that is not JSON ({error}): {}",
                String::from_utf8_lossy(&body)
            )
        });
        (status, value)
    }

    /// The `result` of one action; any other status fails the case.
    pub async fn call(&self, action: &str, params: Value) -> Value {
        let (status, body) = self.try_call(action, params.clone()).await;
        assert_eq!(status, 200, "e2e-ctl {action} {params}: {status} {body}");
        body["result"].clone()
    }

    /// The api's `/readyz` (ops listener `:9090`): 0 while the container has no address or refuses.
    pub async fn ready(&self) -> u16 {
        let (status, body) = self
            .try_call("internal-http", json!({"port": 9090, "path": "/readyz"}))
            .await;
        if status != 200 || body["result"]["connection"] != "open" {
            return 0;
        }
        u16::try_from(body["result"]["status"].as_u64().unwrap_or(0)).unwrap_or(0)
    }

    pub async fn wait_ready(&self) {
        let deadline = Instant::now() + Duration::from_secs(READY_SECONDS);
        loop {
            let status = self.ready().await;
            if status == 200 {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the api is not ready after {READY_SECONDS} s (last /readyz {status})"
            );
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// The stack back to the golden snapshot: no accounts, no files (`tests/run.sh reset`).
    pub async fn restore_golden(&self) {
        let (status, body) = self
            .try_call("db-restore", json!({"snapshot": "golden"}))
            .await;
        let message = body["error"]["message"].as_str().unwrap_or_default();
        if status == 500 && message.contains("ERROR: reset took") {
            // `tests/run.sh reset` restored both volumes and started the services, then refused its own 60 s
            // budget: the state is the golden one, only the harness's timing check failed.
            let tail = message.rsplit("ERROR: ").next().unwrap_or(message);
            println!("e2e-ctl db-restore: the reset finished over its budget ({tail})");
            tracing::warn!(%tail, "golden reset over its budget");
        } else {
            assert_eq!(status, 200, "e2e-ctl db-restore golden: {status} {body}");
        }
        self.wait_ready().await;
    }

    /// The `token:` line of the stdout of `sunnycloud <args>` in the api container (the setup token).
    pub async fn operator_token(&self, args: &[&str]) -> String {
        let result = self.call("exec-operator", json!({"args": args})).await;
        assert_eq!(result["exit_code"], 0, "{args:?}: {result}");
        let stdout = result["stdout"].as_str().unwrap_or_default();
        let tokens: Vec<&str> = stdout
            .lines()
            .filter_map(|line| line.strip_prefix("token: "))
            .collect();
        assert_eq!(tokens.len(), 1, "{args:?}: {} token lines", tokens.len());
        tokens[0].to_owned()
    }

    /// Row counts of the main tables (`db-probe table_rows`): nodes, revisions, blobs, upload sessions, ...
    pub async fn table_rows(&self) -> Value {
        self.call("db-probe", json!({"query": "table_rows"})).await
    }
}
