//! AZ-4422: the version the binary reports is the image's `VERSION` build argument, from one function.

use std::process::Command;

use sunnycloud_server::build_info::VERSION;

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
