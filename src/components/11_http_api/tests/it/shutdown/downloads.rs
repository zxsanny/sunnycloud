use hyper::StatusCode;
use std::time::Duration;

use super::support::{
    GRACE, LONG_JOB, Rig, SHORT_JOB, Wire, input_request, short_body_len, spawn_exchange,
};

/// `run` must return this soon after the grace ends (AC-3).
const RETURN_SLACK: Duration = Duration::from_secs(1);

/// A 1 s and a 5 s download are running when the signal arrives, with a grace of 2 s.
async fn short_and_long(wire: Wire) {
    // Arrange
    let mut rig = Rig::start().await;
    let short = spawn_exchange(rig.internal, wire, input_request(SHORT_JOB));
    let long = spawn_exchange(rig.internal, wire, input_request(LONG_JOB));
    rig.jobs.wait_downloads(2).await;

    // Act
    let signalled_at = rig.send_signal();
    let short = short.await.expect("short download task");
    let long = long.await.expect("long download task");
    let outcome = rig.finished().await;
    let returned_after = signalled_at.elapsed();

    // Assert
    assert_eq!(short.status, StatusCode::OK, "{wire:?}");
    assert_eq!(
        short.body.expect("the short download completes").len(),
        short_body_len(),
        "{wire:?}"
    );
    assert_eq!(
        long.status,
        StatusCode::OK,
        "{wire:?}: the head went out before the cut"
    );
    let failure = long
        .body
        .expect_err("a download cut at the end of the grace never ends as a clean short body");
    eprintln!("the {wire:?} long download ended with: {failure:?}");
    let cut_after = long.body_ended_at.duration_since(signalled_at);
    assert!(
        (GRACE..GRACE + RETURN_SLACK).contains(&cut_after),
        "{wire:?}: the long download ended {cut_after:?} after the signal"
    );
    outcome.unwrap_or_else(|error| panic!("{wire:?}: run did not return Ok: {error:?}"));
    assert!(
        returned_after < GRACE + RETURN_SLACK,
        "{wire:?}: run returned {returned_after:?} after the signal"
    );
}

/// IT-11-16: over HTTP/1 a short download finishes and a long one is cut at the end of the grace; over HTTP/2 the
/// long one is reset. Both wires run at the same time, each against its own server, so the two waits overlap.
#[tokio::test]
async fn a_short_download_finishes_and_a_long_one_is_cut_at_the_end_of_the_grace_over_http1_and_http2()
 {
    tokio::join!(short_and_long(Wire::H1), short_and_long(Wire::H2));
}
