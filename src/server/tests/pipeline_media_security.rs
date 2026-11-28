//! AZ-3848 (E-18/c13), harness H1, wire form: the security cases of 08 over HTTP on the real `sunnycloud serve` binary,
//! on PostgreSQL 18, a blob volume and the real 02, 03, 04 and 08. ST-08-1 (AC-79): an admin session, a device token
//! and a session cookie on every worker route of `:8081` get the answer of no credential at all, and the worker secret
//! on the public listener's account and admin routes is no principal (401). ST-08-2 (AC-25): a worker that does not
//! hold a job gets 409 `lease_lost` on each of its calls, no input byte and no change. ST-08-4 (AC-59): another
//! account gets the 404 of an unknown node on the thumbnail and transcode routes and no state from
//! `thumbnail-states`, and 1,001 hashes are 422 `batch_too_large`.
//!
//! The 403 shape compared here is IT-08-16's (`pipeline_media_wire.rs`); the port forms are
//! `08_media_jobs/tests/media/worker_facade.rs` (ST-08-2), `derived_open.rs` and `thumb_states.rs` (ST-08-4).

mod pipeline_support;
mod root_support;
mod serve_support;

use pipeline_support::media::{WEBP, WORKER_TOKEN, jpeg_bytes, mp4_bytes, volume_files};
use pipeline_support::{Pipeline, uuid_of};
use serde_json::{Value, json};
use serve_support::http::{Response, call, send};
use sqlx::Connection;
use uuid::Uuid;

const WORKER_JOBS: &str = "/api/v1/worker-jobs";
const STATES: &str = "/api/v1/thumbnail-states";

/// Status, headers and body of a refusal without what differs per request: the `X-Request-Id` and `Date` headers
/// and the body's `request_id`, which repeats `X-Request-Id`.
fn comparable(answer: &Response) -> (u16, Vec<(String, String)>, Value) {
    let headers = answer
        .headers
        .iter()
        .filter(|(name, _)| name != "x-request-id" && name != "date")
        .cloned()
        .collect();
    let mut body = answer.json();
    if let Some(members) = body.as_object_mut() {
        members.remove("request_id");
    }
    (answer.status, headers, body)
}

/// Every worker operation of `worker_job_protocol.md`: method, path, body and its type.
fn worker_routes(job: Uuid) -> Vec<(&'static str, String, Vec<u8>, &'static str)> {
    let json_body = |text: &str| (text.as_bytes().to_vec(), "application/json");
    let (claim, claim_type) = json_body(r#"{"lane":"image"}"#);
    let (result, result_type) = json_body(r#"{"outcome":"obsolete"}"#);
    let (failure, failure_type) = json_body(r#"{"code":"x","disposition":"retry"}"#);
    let (status, status_type) = json_body(r#"{"decoder_ok":true,"image_age_days":1}"#);
    let job_path = |rest: &str| format!("{WORKER_JOBS}/{job}/{rest}");
    vec![
        ("POST", format!("{WORKER_JOBS}/claims"), claim, claim_type),
        ("PUT", job_path("lease"), Vec::new(), "application/json"),
        ("DELETE", job_path("lease"), Vec::new(), "application/json"),
        ("GET", job_path("input"), Vec::new(), "application/json"),
        (
            "PUT",
            job_path("outputs/thumb"),
            WEBP.to_vec(),
            "image/webp",
        ),
        ("PUT", job_path("result"), result, result_type),
        ("POST", job_path("failure"), failure, failure_type),
        ("PUT", format!("{WORKER_JOBS}/status"), status, status_type),
    ]
}

/// The `worker_status` rows: one per worker that reported its status.
async fn worker_reports(pipeline: &Pipeline) -> i64 {
    let mut admin = pipeline.stack.root.db.admin().await;
    let count = sqlx::query_scalar("SELECT count(*) FROM worker_status")
        .fetch_one(&mut admin)
        .await
        .expect("count the status rows");
    admin.close().await.expect("close admin connection");
    count
}

fn assert_lease_lost(name: &str, answer: &Response) {
    assert_eq!(
        (answer.status, answer.code()),
        (409, "lease_lost".to_owned()),
        "{name}: {answer:?}"
    );
    let body = answer.json();
    for member in ["job_id", "kind", "content_hash", "lease_ms", "attempt"] {
        assert!(body.get(member).is_none(), "{name}: job data in {body}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn st_08_1_user_credentials_on_worker_routes_get_the_no_credential_403_and_the_worker_secret_is_no_principal()
 {
    // Arrange: an admin account with its session and a device; a photo whose job w1 holds, so a leaked route shows.
    let pipeline = Pipeline::start(&[]).await;
    pipeline.make_admin().await;
    let folder = pipeline.folder("st1");
    pipeline.commit_file(folder, "photo.jpg", &jpeg_bytes(40_000, 1));
    let job = uuid_of(&pipeline.claim_image("w1").json(), "job_id");
    let before = pipeline.job(job).await;
    let session = pipeline.account.token.clone();
    let credentials = [
        (
            "admin session",
            ("Authorization", format!("Bearer {session}")),
        ),
        (
            "device token",
            ("Authorization", format!("Bearer {}", pipeline.device)),
        ),
        (
            "session cookie",
            ("Cookie", format!("__Host-session={session}")),
        ),
    ];
    let public = pipeline.stack.ports.public;
    let admin_check = call(public, "GET", "/api/v1/admin/users", &session, &[], b"");

    // Act
    let mut refused = Vec::new();
    for (method, path, body, content_type) in worker_routes(job) {
        let base = vec![
            ("X-Worker-Id", "w1".to_owned()),
            ("Content-Type", content_type.to_owned()),
        ];
        let internal = pipeline.stack.ports.internal;
        let none = send(internal, method, &path, &base, &body);
        for (name, credential) in &credentials {
            let mut headers = base.clone();
            headers.push((credential.0, credential.1.clone()));
            let answer = send(internal, method, &path, &headers, &body);
            refused.push((
                format!("{name} on {method} {path}"),
                answer,
                comparable(&none),
            ));
        }
    }
    let mut secret_on_public = Vec::new();
    for path in ["/api/v1/accounts/me", "/api/v1/admin/users"] {
        let none = send(public, "GET", path, &[], b"");
        let answer = call(public, "GET", path, WORKER_TOKEN, &[], b"");
        secret_on_public.push((path, answer, none));
    }

    // Assert
    assert_eq!(
        admin_check.status, 200,
        "the session is an admin's: {admin_check:?}"
    );
    for (name, answer, none) in &refused {
        assert_eq!(answer.status, 403, "{name}: {answer:?}");
        assert_eq!(
            &comparable(answer),
            none,
            "{name} differs from no credential"
        );
    }
    for (path, answer, none) in &secret_on_public {
        println!(
            "ST-08-1 worker secret on GET {path}: {} {}; no credential: {} {}",
            answer.status,
            answer.code(),
            none.status,
            none.code()
        );
        assert_eq!(answer.status, 401, "GET {path}: {answer:?}");
        assert_eq!(
            comparable(answer),
            comparable(none),
            "GET {path}: the worker secret is no principal, as no credential"
        );
    }
    assert_eq!(
        pipeline.job(job).await,
        before,
        "a refused call changed the job"
    );
    assert_eq!(
        worker_reports(&pipeline).await,
        0,
        "a refused status call was recorded"
    );
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn st_08_2_a_worker_that_does_not_hold_the_job_gets_409_on_each_call_no_input_byte_and_no_change()
 {
    // Arrange: w1 holds the photo's job with a live lease; w2 has the valid secret and its own id.
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("st2");
    let photo = jpeg_bytes(300_000, 2);
    pipeline.commit_file(folder, "photo.jpg", &photo);
    let job = uuid_of(&pipeline.claim_image("w1").json(), "job_id");
    let before = pipeline.job(job).await.expect("the held job");
    let files_before = volume_files(&pipeline.stack.blob_root());
    let path = |rest: &str| format!("{WORKER_JOBS}/{job}/{rest}");

    // Act
    let input = pipeline.job_input("w2", job);
    let calls = [
        (
            "output",
            pipeline.put_output_as("w2", job, "thumb", "image/webp", &WEBP, Some((320, 240))),
        ),
        (
            "result",
            pipeline.worker_call(
                WORKER_TOKEN,
                "w2",
                "PUT",
                &path("result"),
                r#"{"outcome":"skipped_compliant"}"#,
            ),
        ),
        (
            "failure",
            pipeline.worker_call(
                WORKER_TOKEN,
                "w2",
                "POST",
                &path("failure"),
                r#"{"code":"decode_failed","disposition":"permanent"}"#,
            ),
        ),
        ("extend lease", pipeline.extend_lease("w2", job)),
        (
            "release",
            pipeline.worker_call(WORKER_TOKEN, "w2", "DELETE", &path("lease"), ""),
        ),
    ];
    let after = pipeline.job(job).await.expect("the held job");
    let derived = pipeline.derived_rows().await;
    let files_after = volume_files(&pipeline.stack.blob_root());
    let spoofed = pipeline.job_input("w1", job);
    let holder = pipeline.extend_lease("w1", job);

    // Assert
    let code: Value = serde_json::from_slice(&input.body).expect("a problem body");
    assert_eq!(
        (input.status, code["code"].clone(), input.blocks.len()),
        (409, json!("lease_lost"), 0),
        "the non-holder's input"
    );
    assert!(
        input.body.len() < 1024 && !input.body.windows(4).any(|w| w == [0xff, 0xd8, 0xff, 0xe0]),
        "an input byte reached the non-holder"
    );
    for (name, answer) in &calls {
        assert_lease_lost(name, answer);
    }
    assert_eq!(after, before, "a non-holder's call changed the job");
    assert_eq!((after.0.status.as_str(), after.0.attempts), ("running", 1));
    assert_eq!(derived, [], "a non-holder's output was stored");
    assert_eq!(files_after, files_before, "a blob file was written");
    assert_eq!(
        pipeline.surplus_blobs().await,
        Vec::<Uuid>::new(),
        "a blob row was kept"
    );
    // Accepted risk (worker_job_protocol.md): one shared secret and no per-worker credential, so a worker that sends
    // the holder's `X-Worker-Id` is the holder. Recorded, not refused.
    println!(
        "ST-08-2 spoofed X-Worker-Id of the holder: input {} with {:?} bytes (accepted by design)",
        spoofed.status, spoofed.length
    );
    assert_eq!(
        (spoofed.status, spoofed.length),
        (200, Some(photo.len() as u64))
    );
    assert_eq!(holder.status, 200, "the holder keeps its lease: {holder:?}");
    pipeline.finish().await;
}

/// `method path` on the public listener as `token`, with a JSON body when one is given.
fn as_token(pipeline: &Pipeline, token: &str, method: &str, path: &str, body: &Value) -> Response {
    let (headers, bytes) = if body.is_null() {
        (Vec::new(), Vec::new())
    } else {
        let json_type = ("Content-Type", "application/json".to_owned());
        (vec![json_type], body.to_string().into_bytes())
    };
    call(
        pipeline.stack.ports.public,
        method,
        path,
        token,
        &headers,
        &bytes,
    )
}

fn hashes_body(hashes: &[String]) -> Value {
    json!({ "content_hashes": hashes })
}

#[tokio::test(flavor = "multi_thread")]
async fn st_08_4_another_account_gets_the_unknown_node_404_on_media_routes_no_state_and_1001_hashes_are_422()
 {
    // Arrange: account A with a ready thumbnail and preview on a photo and a stored transcode of a clip.
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("st4");
    let (photo, _) = pipeline.commit_file(folder, "photo.jpg", &jpeg_bytes(40_000, 4));
    let (clip, _) = pipeline.commit_file(folder, "clip.mp4", &mp4_bytes(60_000, 5));
    let stills = pipeline.claim_kind("w1", "image", "stills");
    for (kind, size) in [("preview", (1440, 1080)), ("thumb", (320, 240))] {
        let posted = pipeline.put_output_as("w1", stills, kind, "image/webp", &WEBP, Some(size));
        assert_eq!(posted.status, 204, "{posted:?}");
    }
    let transcode = pipeline.claim_kind("w1", "video", "transcode");
    let video = mp4_bytes(50_000, 6);
    let posted = pipeline.put_output_as(
        "w1",
        transcode,
        "transcode",
        "video/mp4",
        &video,
        Some((1280, 720)),
    );
    assert_eq!(posted.status, 204, "{posted:?}");
    let hashes: Vec<String> = [photo, clip]
        .iter()
        .map(|node| {
            pipeline.node(*node)["content_hash"]
                .as_str()
                .expect("a hash")
                .to_owned()
        })
        .collect();
    let other = pipeline.stack.account().await;
    let other_device = pipeline.stack.device_token(&other).await;
    let unknown = Uuid::new_v4();
    let routes = |node: Uuid, clip_node: Uuid| {
        [
            ("GET", format!("/api/v1/nodes/{node}/thumbnail?size=small")),
            ("HEAD", format!("/api/v1/nodes/{node}/thumbnail?size=small")),
            (
                "GET",
                format!("/api/v1/nodes/{node}/thumbnail?size=preview"),
            ),
            ("GET", format!("/api/v1/nodes/{clip_node}/transcode")),
        ]
    };

    // Act
    let owner: Vec<Response> = routes(photo, clip)
        .iter()
        .map(|(method, path)| as_token(&pipeline, &pipeline.device, method, path, &Value::Null))
        .collect();
    let owner_states = as_token(
        &pipeline,
        &pipeline.device,
        "POST",
        STATES,
        &hashes_body(&hashes),
    );
    let mut foreign = Vec::new();
    for token in [other.token.as_str(), other_device.as_str()] {
        let probes = routes(photo, clip)
            .into_iter()
            .zip(routes(unknown, unknown));
        for ((method, path), (_, unknown_path)) in probes {
            let answer = as_token(&pipeline, token, method, &path, &Value::Null);
            let baseline = as_token(&pipeline, token, method, &unknown_path, &Value::Null);
            foreign.push((format!("{method} {path}"), answer, baseline));
        }
    }
    let foreign_states = as_token(
        &pipeline,
        &other.token,
        "POST",
        STATES,
        &hashes_body(&hashes),
    );
    let thousand = hashes_body(&vec![hashes[0].clone(); 1_000]);
    let at_limit = as_token(&pipeline, &other_device, "POST", STATES, &thousand);
    let over = hashes_body(&vec![hashes[0].clone(); 1_001]);
    let over_limit = as_token(&pipeline, &other_device, "POST", STATES, &over);

    // Assert
    let owner_statuses: Vec<u16> = owner.iter().map(|answer| answer.status).collect();
    assert_eq!(
        owner_statuses,
        [200, 200, 200, 200],
        "A reads its own: {owner:?}"
    );
    assert_eq!(owner[0].body, WEBP, "A's thumbnail is the stored WebP");
    assert_eq!(
        owner_states.json()["states"][&hashes[0]],
        "ready",
        "{owner_states:?}"
    );
    for (name, answer, baseline) in &foreign {
        assert_eq!(answer.status, 404, "{name}: {answer:?}");
        assert!(
            !answer.body.starts_with(b"RIFF") && !answer.body.windows(4).any(|w| w == b"ftyp"),
            "{name}: a derived byte of A reached B"
        );
        if !name.starts_with("HEAD") {
            assert_eq!(
                comparable(answer),
                comparable(baseline),
                "{name}: B can tell A's node from none"
            );
        }
    }
    assert_eq!(
        (
            foreign_states.status,
            foreign_states.json()["states"].clone()
        ),
        (200, json!({})),
        "B sees no state of A"
    );
    assert_eq!(at_limit.status, 200, "{at_limit:?}");
    assert_eq!(
        (over_limit.status, over_limit.code()),
        (422, "batch_too_large".to_owned())
    );
    pipeline.finish().await;
}
