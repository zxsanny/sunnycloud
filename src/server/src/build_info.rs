//! The version this binary reports: the image's `VERSION` build argument, which `deploy/docker/api.Dockerfile`
//! hands to the compiler as `SUNNYCLOUD_BUILD_VERSION`, or the package version in a plain `cargo build`.

/// The release version (`1.2.3`) or the non-release value of the build (`0.0.0-ci`, `dev`), reported as is.
pub const VERSION: &str = resolve(
    option_env!("SUNNYCLOUD_BUILD_VERSION"),
    env!("CARGO_PKG_VERSION"),
);

const fn resolve(build: Option<&'static str>, package: &'static str) -> &'static str {
    match build {
        Some(version) if !version.is_empty() => version,
        _ => package,
    }
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn a_build_value_wins_and_is_reported_as_is() {
        // Arrange
        let package = "0.1.0";

        // Act
        let release = resolve(Some("1.2.3"), package);
        let ci = resolve(Some("0.0.0-ci"), package);
        let dev = resolve(Some("dev"), package);

        // Assert
        assert_eq!((release, ci, dev), ("1.2.3", "0.0.0-ci", "dev"));
    }

    #[test]
    fn an_unset_or_empty_build_value_falls_back_to_the_package_version() {
        // Arrange
        let package = "0.1.0";

        // Act
        let unset = resolve(None, package);
        let empty = resolve(Some(""), package);

        // Assert
        assert_eq!((unset, empty), (package, package));
    }
}
