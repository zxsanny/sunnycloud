//! AC-1: every type of the three modules serialises to JSON and parses back equal.

use crate::common;

use common::*;

#[test]
fn types_module_round_trips() {
    for lane in LANES {
        round_trip(&lane);
    }
    for kind in JOB_KINDS {
        round_trip(&kind);
    }
    for kind in DERIVED_KINDS {
        round_trip(&kind);
    }
    for outcome in SKIP_OUTCOMES {
        round_trip(&outcome);
    }
    for disposition in DISPOSITIONS {
        round_trip(&disposition);
    }
    for result in FAIL_RESULTS {
        round_trip(&result);
    }
    round_trip(&claimed_job());
    round_trip(&lease_extended());
    round_trip(&output_meta());
    round_trip(&failure_report());
    round_trip(&worker_status());
}

#[test]
fn types_with_absent_optionals_round_trip() {
    let meta = media_shared::types::OutputMeta {
        media_type: "image/webp".to_owned(),
        width: None,
        height: None,
        duration_ms: None,
    };

    round_trip(&meta);
}

#[test]
fn claimed_job_extremes_round_trip() {
    let mut job = claimed_job();
    job.params_version = u32::MAX;
    job.attempt = u32::MAX;
    job.lease_ms = u64::MAX;
    job.content_hash = sc_ids::FileHash::from_bytes([0xff; 32]);

    round_trip(&job);
}
