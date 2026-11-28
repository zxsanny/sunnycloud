//! Reading the argv log of the `test-stubs` variant (`Decoder::stub_log`): one JSON line per tool
//! call with `tool`, `argv`, `env` (pairs), `limits` and `parent`.

use serde_json::Value;

/// The whole environment of one logged call, sorted by name.
pub fn env_of(call: &Value) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = call["env"]
        .as_array()
        .expect("a logged call has an env list")
        .iter()
        .map(|pair| {
            let text = |at: usize| {
                pair[at]
                    .as_str()
                    .expect("an env name and value are text")
                    .to_owned()
            };
            (text(0), text(1))
        })
        .collect();
    pairs.sort();
    pairs
}
