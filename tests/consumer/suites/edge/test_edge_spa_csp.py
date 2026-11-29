"""AZ-4021 AC-1 (IT-16-9, header half; AC-47): every answer of the web app's paths through the release Caddyfile carries
the policy of 16_web_app/description.md section 5 exactly once, and the policy names no host.

The web app is served by the API (containerization.md, "Images"): Caddy proxies every path to the API's public
listener and adds the policy to each answer outside `/api`. The api image carries the web bundle at the default
`web_root` (AZ-3935), so the second case fails, never skips, when the API answers the index with its 404 problem."""
import json
import re

from edgekit import HOSTLESS_SOURCES, SPA_CSP, SPA_DIRECTIVES, directives, fetch, one_value

# The index, an unknown path (/files/x: no client route, the app shows not-found), the public share page, the device page
# and two asset paths; every one gets the index or the asset with the policy.
SPA_PATHS = ["/", "/files/x", "/s/edge-share-token-0123456789", "/device", "/assets/edge-probe.js", "/favicon.svg"]
# Paths the API's router does not count as /api (raw path, case-sensitive: registry/mount.rs), although a matcher that
# lowercases, decodes %XX or merges slashes would: the API answers them as web app paths, so they carry the policy too.
NOT_API_PATHS = ["/API/v1/x", "/Api", "/%61pi/v1/x", "//api/v1/x", "/api%2fv1", "/apix"]
# `/%61pi/...` with a raw `|` is not one of them (observed 2026-11-29): the request-target is not valid as sent, Go
# re-escapes it to `/api/v1/x%7C`, and Caddy's /api matcher and the API's router both see that form. So the request
# takes the /api route and gets the API's own 404 problem without the web app policy, like any /api path: Caddy and
# the API agree on what it is, and no web app answer leaves without the policy.
REESCAPED_TO_API = "/%61pi/v1/x|"


def test_every_answer_of_a_web_app_path_carries_the_spa_policy_once_with_no_host():
    # Arrange
    paths = SPA_PATHS + NOT_API_PATHS

    # Act
    answers = {path: fetch(path)[1] for path in paths}

    # Assert
    counts = {path: len(message.get_all("Content-Security-Policy") or []) for path, message in answers.items()}
    assert counts == {path: 1 for path in paths}, counts
    policies = {path: one_value(message, "Content-Security-Policy") for path, message in answers.items()}
    assert policies == {path: SPA_CSP for path in paths}, policies
    parsed = directives(SPA_CSP)
    assert parsed == SPA_DIRECTIVES, parsed
    assert not {source for sources in parsed.values() for source in sources} - HOSTLESS_SOURCES


def test_the_web_app_paths_serve_the_bundle_with_the_policy():
    # Arrange
    status, headers, body = fetch("/")
    assets = re.findall(r'(?:src|href)="(/assets/[^"]+)"', body.decode("utf-8", "replace"))

    # Act
    fallback = fetch("/files/x")
    share_page = fetch("/s/edge-share-token-0123456789")
    asset = fetch(assets[0]) if assets else (0, None, b"")

    # Assert
    assert (status, headers.get_content_type()) == (200, "text/html"), (status, json.dumps(dict(headers)))
    assert (fallback[0], fallback[2]) == (200, body), "an unknown path does not get the index"
    assert (share_page[0], share_page[2]) == (200, body), "the share page does not get the index"
    assert assets and asset[0] == 200, f"the index names no asset, or it is not served: {assets}"
    script = next(path for path in assets if path.endswith(".js"))
    served = fetch(script)
    assert (served[0], served[1].get_content_type()) == (200, "text/javascript"), script
    for message in (headers, fallback[1], share_page[1], asset[1], served[1]):
        assert message.get_all("Content-Security-Policy") == [SPA_CSP]
        assert message.get_all("X-Content-Type-Options") == ["nosniff"]


def test_a_raw_pipe_after_an_encoded_api_takes_the_api_route_at_caddy_and_at_the_api():
    # Act
    status, headers, body = fetch(REESCAPED_TO_API)

    # Assert
    assert (status, headers.get_content_type()) == (404, "application/problem+json"), (status, body[:200])
    assert json.loads(body)["code"] == "not_found"
    assert SPA_CSP not in (headers.get_all("Content-Security-Policy") or [])
    assert headers.get_all("X-Content-Type-Options") == ["nosniff"]
