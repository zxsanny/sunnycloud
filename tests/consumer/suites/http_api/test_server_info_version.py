"""AZ-4422: `GET /api/v1/server-info` reports the `VERSION` build argument of the api image.

The test stack builds the api image with `VERSION: e2e` (tests/compose.test.yml); a binary that still reported the Rust
package version would answer `0.1.0` here."""
import json

from stackkit import Browser, required_env

IMAGE_VERSION = "e2e"


def test_server_info_reports_the_version_the_image_was_built_with():
    # Arrange
    browser = Browser()

    # Act
    status, _headers, body = browser.request_message(required_env("E2E_BASE_URL") + "/api/v1/server-info")

    # Assert
    assert status == 200, status
    assert json.loads(body)["version"] == IMAGE_VERSION
