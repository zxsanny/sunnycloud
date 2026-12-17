use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::{Value, json};
use sunnycloud_http_api::{Breaking, current_document, diff_documents, vault_document};

const RELEASE: &str = include_str!("../../fixtures/openapi_release.json");

fn release() -> Value {
    serde_json::from_str(RELEASE).expect("the release fixture is JSON")
}

fn mutated(edit: impl FnOnce(&mut Value)) -> Value {
    let mut document = release();
    edit(&mut document);
    document
}

fn reasons(old: &Value, new: &Value) -> Vec<String> {
    diff_documents(old, new)
        .into_iter()
        .map(|b| b.to_string())
        .collect()
}

fn has(found: &[String], text: &str) -> bool {
    found.iter().any(|reason| reason.contains(text))
}

fn schema<'a>(document: &'a mut Value, name: &str) -> &'a mut Value {
    &mut document["components"]["schemas"][name]
}

#[test]
fn a_document_has_no_breaking_change_against_itself() {
    // Arrange
    let document = release();

    // Act
    let found = diff_documents(&document, &document);

    // Assert
    assert_eq!(found, Vec::<Breaking>::new());
    let current: Value = serde_json::from_slice(current_document().as_bytes()).expect("document");
    assert_eq!(diff_documents(&current, &current), Vec::<Breaking>::new());
}

/// IT-11-12: each kind of breaking change is reported with its reason, and each additive change passes.
#[test]
fn breaking_changes_are_reported_and_additive_ones_pass() {
    // Arrange
    let removed_operation = mutated(|d| {
        d["paths"]
            .as_object_mut()
            .expect("paths")
            .remove("/api/v1/nodes/{id}");
    });
    let required_field = mutated(|d| {
        let create = schema(d, "NodeCreate");
        create["properties"]["mime"] = json!({"type": "string"});
        create["required"] = json!(["name", "parent_id", "mime"]);
    });
    let enum_removed = mutated(|d| {
        schema(d, "NodeView")["properties"]["kind"]["enum"] = json!(["file", "folder"])
    });
    let response_field_removed = mutated(|d| {
        schema(d, "NodeView")["properties"]
            .as_object_mut()
            .expect("properties")
            .remove("size");
    });
    let new_optional_field = mutated(|d| {
        schema(d, "NodeCreate")["properties"]["note"] = json!({"type": "string"});
        schema(d, "NodeView")["properties"]["note"] = json!({"type": "string"});
        schema(d, "NodeView")["properties"]["kind"]["enum"] =
            json!(["file", "folder", "symlink", "shortcut"]);
    });
    let new_operation = mutated(|d| {
        d["paths"]["/api/v1/devices"] = json!({"get": {
            "operationId": "get_devices",
            "x-auth-class": "SessionOnly",
            "x-body-class": "None",
            "responses": {"200": {"description": "Success"}}
        }});
    });
    let set_auth = |class: &'static str| {
        mutated(move |d| d["paths"]["/api/v1/nodes/{id}"]["get"]["x-auth-class"] = class.into())
    };
    let auth_cases = [
        ("SessionOnly", true),
        ("Admin", true),
        ("Worker", true),
        ("Public", false),
        ("SessionOrDevice", false),
    ];
    let session_only =
        mutated(|d| d["paths"]["/api/v1/nodes/{id}"]["get"]["x-auth-class"] = "SessionOnly".into());
    let set_body = |class: &'static str| {
        mutated(move |d| d["paths"]["/api/v1/nodes"]["post"]["x-body-class"] = class.into())
    };
    let required_parameter = mutated(|d| {
        d["paths"]["/api/v1/changes"]["get"]["parameters"]
            .as_array_mut()
            .expect("parameters")
            .push(json!({"name": "wait", "in": "query", "required": true, "schema": {"type": "integer"}}));
    });
    let optional_parameter = mutated(|d| {
        d["paths"]["/api/v1/changes"]["get"]["parameters"]
            .as_array_mut()
            .expect("parameters")
            .push(json!({"name": "wait", "in": "query", "required": false, "schema": {"type": "integer"}}));
    });
    let retyped =
        mutated(|d| schema(d, "NodeView")["properties"]["size"]["type"] = "string".into());
    let nested_field_removed = mutated(|d| {
        schema(d, "NodeView")["properties"]["labels"]["items"]["properties"]
            .as_object_mut()
            .expect("properties")
            .remove("text");
    });
    let no_success_response = mutated(|d| {
        d["paths"]["/api/v1/nodes"]["post"]["responses"]
            .as_object_mut()
            .expect("responses")
            .remove("201");
    });

    // Act
    let removed_operation = reasons(&release(), &removed_operation);
    let required_field = reasons(&release(), &required_field);
    let enum_removed = reasons(&release(), &enum_removed);
    let response_field_removed = reasons(&release(), &response_field_removed);
    let new_optional_field = reasons(&release(), &new_optional_field);
    let new_operation = reasons(&release(), &new_operation);
    let auth_found: Vec<_> = auth_cases
        .iter()
        .map(|(class, breaks)| (*class, *breaks, reasons(&release(), &set_auth(class))))
        .collect();
    let loosened = reasons(&session_only, &release());
    let tighter_body = reasons(&release(), &set_body("Auth"));
    let looser_body = reasons(&release(), &set_body("Commit"));
    let required_parameter = reasons(&release(), &required_parameter);
    let optional_parameter = reasons(&release(), &optional_parameter);
    let retyped = reasons(&release(), &retyped);
    let nested_field_removed = reasons(&release(), &nested_field_removed);
    let no_success_response = reasons(&release(), &no_success_response);

    // Assert
    assert_eq!(
        removed_operation,
        ["GET /api/v1/nodes/{id}: operation removed"],
        "a removed operation fails"
    );
    assert_eq!(
        required_field.len(),
        1,
        "a required request field added fails: {required_field:?}"
    );
    assert!(
        has(&required_field, "request field mime became required"),
        "a required request field added fails: {required_field:?}"
    );
    assert!(
        has(&enum_removed, "enum value \"symlink\" removed"),
        "an enum value removed fails: {enum_removed:?}"
    );
    assert!(
        has(&enum_removed, "POST /api/v1/nodes"),
        "an enum value removed names the operation: {enum_removed:?}"
    );
    assert!(
        has(&response_field_removed, "field size removed"),
        "a response field removed fails: {response_field_removed:?}"
    );
    assert!(
        has(&response_field_removed, "GET /api/v1/nodes/{id}"),
        "a response field removed names the operation: {response_field_removed:?}"
    );
    assert_eq!(
        new_optional_field,
        Vec::<String>::new(),
        "a new optional field passes"
    );
    assert_eq!(
        new_operation,
        Vec::<String>::new(),
        "a new operation passes"
    );
    for (class, breaks, found) in &auth_found {
        assert_eq!(
            !found.is_empty(),
            *breaks,
            "SessionOrDevice -> {class}: {found:?}"
        );
    }
    assert_eq!(
        loosened,
        Vec::<String>::new(),
        "a loosened auth class passes"
    );
    assert!(
        has(&tighter_body, "body class tightened"),
        "a tightened body class fails: {tighter_body:?}"
    );
    assert_eq!(
        looser_body,
        Vec::<String>::new(),
        "a looser body class passes"
    );
    assert!(
        has(&required_parameter, "new required query parameter wait"),
        "a new required parameter fails: {required_parameter:?}"
    );
    assert_eq!(
        optional_parameter,
        Vec::<String>::new(),
        "a new optional parameter passes"
    );
    assert!(
        has(&retyped, "type changed from integer to string"),
        "a retyped field fails: {retyped:?}"
    );
    assert!(
        has(&nested_field_removed, "labels[].text")
            || has(&nested_field_removed, "field text removed"),
        "a field removed inside a nested array item fails: {nested_field_removed:?}"
    );
    assert!(
        has(&no_success_response, "response 201 removed"),
        "a removed success response fails: {no_success_response:?}"
    );
}

#[test]
fn a_schema_that_refers_to_itself_is_compared_once() {
    // Arrange
    let new = mutated(|d| {
        schema(d, "NodeView")["properties"]["parent"]
            .as_object_mut()
            .expect("parent")
            .insert("description".into(), "the folder above".into());
    });

    // Act
    let found = reasons(&release(), &new);

    // Assert
    assert_eq!(found, Vec::<String>::new());
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_openapi_diff"))
        .args(args)
        .output()
        .expect("the diff tool starts")
}

fn write(name: &str, document: &Value) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("openapi_diff");
    std::fs::create_dir_all(&dir).expect("scratch directory");
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_vec(document).expect("serialise")).expect("write fixture");
    path
}

#[test]
fn the_tool_exits_0_on_additive_changes_1_on_breaking_ones_and_2_on_bad_input() {
    // Arrange
    let old = write("old.json", &release());
    let additive = write(
        "additive.json",
        &mutated(|d| {
            d["paths"]["/api/v1/devices"] = json!({"get": {"x-auth-class": "SessionOnly", "x-body-class": "None", "responses": {}}});
        }),
    );
    let removed = write(
        "removed.json",
        &mutated(|d| {
            d["paths"]
                .as_object_mut()
                .expect("paths")
                .remove("/api/v1/changes");
        }),
    );
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let (old_path, additive_path, removed_path) = (
        old.to_str().expect("utf8"),
        additive.to_str().expect("utf8"),
        removed.to_str().expect("utf8"),
    );

    // Act
    let passes = run(&["diff", old_path, additive_path]);
    let fails = run(&["diff", old_path, removed_path]);
    let unreadable = run(&["diff", old_path, "/nonexistent/openapi.json"]);
    let usage = run(&["diff"]);

    // Assert
    assert_eq!(passes.status.code(), Some(0), "{}", text(&passes.stderr));
    assert_eq!(fails.status.code(), Some(1));
    assert!(text(&fails.stdout).contains("GET /api/v1/changes: operation removed"));
    assert_eq!(unreadable.status.code(), Some(2));
    assert!(text(&unreadable.stderr).contains("cannot read /nonexistent/openapi.json"));
    assert_eq!(usage.status.code(), Some(2));
}

#[test]
fn the_tool_prints_the_document_with_the_vault_in_every_process() {
    // Arrange
    let expected = vault_document();

    // Act
    let first = run(&["print"]);
    let second = run(&["print"]);

    // Assert
    assert_eq!(first.status.code(), Some(0));
    let mut printed = first.stdout.clone();
    assert_eq!(printed.pop(), Some(b'\n'));
    assert_eq!(printed, expected.as_bytes());
    assert_eq!(first.stdout, second.stdout);
}
