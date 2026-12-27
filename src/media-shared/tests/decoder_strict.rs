//! AC-2: decoder messages reject unknown fields (10 section 3: the decoder is untrusted).
//!
//! Every object of every sample message is mutated in turn with one extra field; each mutant
//! must fail to parse, so a nested struct that forgot `deny_unknown_fields` is found.

use crate::common;

use common::*;
use media_shared::decoder_protocol::{Request, Response};
use media_shared::policy::{Decision, Plan, Probe};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::fmt::Debug;

fn mutants(value: &Value) -> Vec<Value> {
    match value {
        Value::Object(map) => {
            let mut out = Vec::new();
            let mut extra = map.clone();
            extra.insert("extra_field".to_owned(), json!(1));
            out.push(Value::Object(extra));
            for (key, child) in map {
                for mutant in mutants(child) {
                    let mut copy: Map<String, Value> = map.clone();
                    copy.insert(key.clone(), mutant);
                    out.push(Value::Object(copy));
                }
            }
            out
        }
        Value::Array(items) => {
            let mut out = Vec::new();
            for (index, child) in items.iter().enumerate() {
                for mutant in mutants(child) {
                    let mut copy = items.clone();
                    copy[index] = mutant;
                    out.push(Value::Array(copy));
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// Returns the number of mutants checked; `case` names the sample group in every assert message.
fn assert_strict<T: Serialize + DeserializeOwned + PartialEq + Debug>(
    case: &str,
    sample: &T,
) -> usize {
    let value = serde_json::to_value(sample).expect("serialise");
    assert_eq!(
        &serde_json::from_value::<T>(value.clone()).expect("original parses"),
        sample,
        "case {case}: the original round-trips"
    );
    let all = mutants(&value);
    for mutant in &all {
        assert!(
            serde_json::from_value::<T>(mutant.clone()).is_err(),
            "case {case}: accepted {mutant} for {value}"
        );
    }
    all.len()
}

#[test]
fn every_decoder_message_and_shared_policy_type_on_the_socket_rejects_an_extra_field() {
    // Act and Assert: one pass per sample group
    for request in requests() {
        let checked = assert_strict("request", &request);
        if !matches!(request, Request::Cancel) {
            assert!(checked >= 1, "case request: no mutant for {request:?}");
        }
    }
    for response in responses() {
        assert_strict("response", &response);
    }
    for event in events() {
        assert_strict("event", &event);
    }
    for error in decode_errors() {
        assert_strict("decode error", &error);
    }
    assert!(
        assert_strict("shared policy type: video probe", &video_probe()) >= 3,
        "case shared policy type: video probe has too few mutants"
    );
    assert!(
        assert_strict("shared policy type: photo probe", &photo_probe()) >= 2,
        "case shared policy type: photo probe has too few mutants"
    );
    for plan in plans() {
        assert_strict("shared policy type: plan", &plan);
    }
    assert_strict(
        "shared policy type: decision",
        &Decision::Transcode(transcode_plan()),
    );
    assert_strict("shared policy type: capabilities", &capabilities());
    assert_strict("shared policy type: limits", &limits());
}

#[test]
fn a_string_where_a_plan_field_is_an_enumeration_fails_to_parse() {
    let plan = r#"{"transcode":{"params_version":1,"encoder":"libx264 -vf movie=/etc/passwd","scale_to_short_edge":1080,"tone_map":true,"audio":"aac","faststart":true}}"#;

    assert!(serde_json::from_str::<Plan>(plan).is_err());
}

#[test]
fn an_unknown_enumeration_value_fails_to_parse() {
    assert!(serde_json::from_str::<Request>(r#"{"launch":{"protocol":2}}"#).is_err());
    assert!(serde_json::from_str::<Response>(r#""finished""#).is_err());
    assert!(
        serde_json::from_str::<Probe>(&json_of(&json!({
            "kind": "audio", "container": "x", "moov_first": true,
            "video": null, "audio": null, "duration_ms": null
        })))
        .is_err()
    );
}

#[test]
fn a_missing_required_field_fails_to_parse() {
    assert!(serde_json::from_str::<Request>(r#"{"hello":{}}"#).is_err());
    assert!(
        serde_json::from_str::<Response>(r#"{"image_result":{"width":1,"height":1}}"#).is_err()
    );
}

#[test]
fn job_dtos_of_the_worker_routes_are_not_strict() {
    let lease = r#"{"lease_ms":5,"added_later":true}"#;

    let parsed = serde_json::from_str::<media_shared::types::LeaseExtended>(lease);

    assert_eq!(parsed.expect("lenient").lease_ms, 5);
}
