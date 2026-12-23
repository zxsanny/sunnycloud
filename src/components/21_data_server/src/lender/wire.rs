//! The JSON the lending computer sends and reads (11's lent computer routes).

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use contracts::{CopyAnswer, CopyQuestion, LentFile, LentSpace, LentWork};
use serde_json::{Value, json};
use uuid::Uuid;

pub(super) fn joined(value: &Value) -> Option<String> {
    value.get("token")?.as_str().map(str::to_owned)
}

pub(super) fn space(space: LentSpace) -> Value {
    json!({"limit_bytes": space.limit, "used_bytes": space.used, "free_bytes": space.free})
}

pub(super) fn files(files: &[LentFile]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|file| json!({"blob_id": file.blob_id, "stored_len": file.stored_len}))
        .collect();
    json!({"files": files})
}

pub(super) fn ids(ids: &[Uuid]) -> Value {
    json!({"blob_ids": ids})
}

pub(super) fn answers(answers: &[CopyAnswer]) -> Value {
    let answers: Vec<Value> = answers
        .iter()
        .map(|answer| {
            json!({"question_id": answer.question_id, "digest": STANDARD.encode(answer.digest)})
        })
        .collect();
    json!({"answers": answers})
}

/// The orders. Anything missing or malformed makes the whole answer unusable: nothing is erased on a guess.
pub(super) fn work(value: &Value) -> Option<LentWork> {
    if value.get("erase_everything")?.as_bool()? {
        return Some(LentWork::EraseEverything);
    }
    Some(LentWork::Some {
        erase: list(value, "erase", id)?,
        fetch: list(value, "fetch", file)?,
        questions: list(value, "questions", |question| {
            Some(CopyQuestion {
                id: id(question.get("id")?)?,
                blob_id: id(question.get("blob_id")?)?,
                key: STANDARD
                    .decode(question.get("key")?.as_str()?)
                    .ok()?
                    .try_into()
                    .ok()?,
            })
        })?,
        offer: list(value, "offer", file)?,
    })
}

fn list<T>(value: &Value, name: &str, item: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    value.get(name)?.as_array()?.iter().map(item).collect()
}

fn id(value: &Value) -> Option<Uuid> {
    Uuid::parse_str(value.as_str()?).ok()
}

fn file(value: &Value) -> Option<LentFile> {
    Some(LentFile {
        blob_id: id(value.get("blob_id")?)?,
        stored_len: value.get("stored_len")?.as_u64().filter(|len| *len > 0)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_with_anything_missing_or_malformed_is_no_order() {
        // Arrange
        let good = json!({
            "erase_everything": false, "erase": [Uuid::nil()], "fetch": [], "questions": [], "offer": []
        });
        let mut without_flag = good.clone();
        without_flag
            .as_object_mut()
            .expect("an object")
            .remove("erase_everything");
        let mut bad_id = good.clone();
        bad_id["erase"] = json!(["all"]);
        let mut empty_file = good.clone();
        empty_file["fetch"] = json!([{"blob_id": Uuid::nil(), "stored_len": 0}]);

        // Act
        let refused = [&without_flag, &bad_id, &empty_file, &json!({})].map(work);

        // Assert
        assert!(matches!(work(&good), Some(LentWork::Some { erase, .. }) if erase.len() == 1));
        assert!(refused.iter().all(Option::is_none));
    }
}
