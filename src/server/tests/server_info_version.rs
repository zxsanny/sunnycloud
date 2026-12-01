//! AZ-4422: the version the binary reports is the image's `VERSION` build argument, from one function.

use std::path::PathBuf;
use std::process::Command;

use sunnycloud_server::build_info::VERSION;

fn dockerfile() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../deploy/docker/api.Dockerfile");
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn the_reported_version_is_the_build_value_or_the_package_version() {
    // Arrange
    let build = option_env!("SUNNYCLOUD_BUILD_VERSION").filter(|value| !value.is_empty());

    // Act
    let expected = build.unwrap_or(env!("CARGO_PKG_VERSION"));

    // Assert
    assert_eq!(VERSION, expected);
}

#[test]
fn the_binary_reports_that_version() {
    // Arrange
    let mut command = Command::new(env!("CARGO_BIN_EXE_sunnycloud"));
    command.args(["--json", "version"]).env_clear();
    command.envs(std::env::var("LLVM_PROFILE_FILE").map(|path| ("LLVM_PROFILE_FILE", path)));

    // Act
    let output = command.output().expect("the binary starts");

    // Assert
    let object: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("one JSON object");
    assert_eq!(object["data"]["version"], VERSION);
}

#[test]
fn the_image_build_passes_version_to_the_server_compile_after_the_dependency_layers() {
    // Arrange
    let text = dockerfile();
    let builder = text
        .split("AS builder")
        .nth(1)
        .and_then(|stage| stage.split("\nFROM ").next())
        .expect("api.Dockerfile has a builder stage");
    let line = |needle: &str| {
        builder
            .lines()
            .position(|line| line.starts_with(needle))
            .unwrap_or_else(|| panic!("the builder stage has no `{needle}` line"))
    };

    // Act
    let cook = line("RUN cargo chef cook");
    let arg = line("ARG VERSION");
    let build = line("RUN SUNNYCLOUD_BUILD_VERSION=\"${VERSION}\" cargo build --release");

    // Assert
    assert!(
        cook < arg && arg < build,
        "VERSION must enter after the cook layer, right before the build"
    );
}
