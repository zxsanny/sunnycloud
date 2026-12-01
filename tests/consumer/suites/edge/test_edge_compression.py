"""AZ-4420 (web-bundle-compression): the release Caddyfile compresses the web app's files and never an `/api` answer.

`encode zstd gzip` sits in the web app's `handle` only (deploy/compose/Caddyfile; `deploy/tests/check-caddyfile.sh` pins
its place in the adapted config). This suite fetches through Caddy with `Accept-Encoding` and checks what the browser
gets: a compressed body that decodes to the identity body, the one policy still on the answer, `Vary` so a cache keeps
the variants apart, and no `Content-Encoding` on `/api` (no compression of API answers, so no compression oracle on
them). The test client does not decompress, so the bytes are the wire bytes."""
import gzip
import re

from edgekit import SPA_CSP, fetch, one_value


def _asset_paths():
    """The bundle's main script and its `.wasm`: hashed files under `/assets/`. The module is named in the main script
    or in a script the main one names (the transfer worker holds it)."""
    index = fetch("/")[2].decode("utf-8", "replace")
    script = next(path for path in re.findall(r'(?:src|href)="(/assets/[^"]+\.js)"', index))
    body = fetch(script)[2].decode("utf-8", "replace")
    for source in [body] + [fetch(f"/assets/{name}")[2].decode("utf-8", "replace")
                            for name in dict.fromkeys(re.findall(r"assets/([A-Za-z0-9_.\-]+\.js)", body))]:
        wasm = re.search(r"assets/([A-Za-z0-9_.\-]+\.wasm)", source)
        if wasm:
            return script, f"/assets/{wasm.group(1)}"
    return script, None


def _vary_names(message):
    return {name.strip().lower() for value in message.get_all("Vary") or [] for name in value.split(",")}


def test_a_hashed_script_asks_for_gzip_and_gets_it_with_one_policy_and_vary():
    # Arrange
    script, _ = _asset_paths()
    identity = fetch(script)

    # Act
    status, headers, wire = fetch(script, headers={"Accept-Encoding": "gzip"})

    # Assert
    assert (status, headers.get("Content-Encoding")) == (200, "gzip"), dict(headers)
    assert gzip.decompress(wire) == identity[2], "the gzip body does not decode to the identity body"
    assert len(wire) < len(identity[2]), (len(wire), len(identity[2]))
    assert "accept-encoding" in _vary_names(headers), headers.get_all("Vary")
    assert one_value(headers, "Content-Security-Policy") == SPA_CSP
    assert identity[1].get("Content-Encoding") is None, "an answer without Accept-Encoding must stay identity"


def test_the_wasm_module_of_the_bundle_is_compressed_too():
    # Arrange
    _, wasm = _asset_paths()
    assert wasm, "the main script names no .wasm asset: the bundle layout changed, find the module another way"
    identity = fetch(wasm)

    # Act
    status, headers, wire = fetch(wasm, headers={"Accept-Encoding": "gzip"})

    # Assert
    assert (status, identity[0]) == (200, 200), (status, identity[0])
    assert headers.get("Content-Encoding") == "gzip", f"application/wasm is not compressed: {dict(headers)}"
    assert gzip.decompress(wire) == identity[2]


def test_the_index_and_the_spa_fallback_keep_the_policy_and_the_body_under_compression():
    # The index is a few hundred bytes, under Caddy's minimum length for `encode` (512): it may go out identity. Either
    # way the body decodes to the identity body and the one policy stays on it.
    # Arrange
    identity = fetch("/")[2]

    # Act
    paths = ("/", "/files/x", "/s/edge-share-token-0123456789")
    answers = {path: fetch(path, headers={"Accept-Encoding": "gzip"}) for path in paths}

    # Assert
    for path, (status, headers, wire) in answers.items():
        body = gzip.decompress(wire) if headers.get("Content-Encoding") == "gzip" else wire
        assert (status, body) == (200, identity), (path, status, dict(headers))
        assert one_value(headers, "Content-Security-Policy") == SPA_CSP, path


def test_zstd_is_negotiated_when_the_client_prefers_it():
    # Arrange
    script, _ = _asset_paths()

    # Act
    status, headers, _wire = fetch(script, headers={"Accept-Encoding": "zstd"})

    # Assert
    assert (status, headers.get("Content-Encoding")) == (200, "zstd"), dict(headers)


def test_an_api_answer_is_never_compressed_whatever_the_client_accepts():
    # Arrange
    paths = ["/api/v1/server-info", "/api/v1/auth/providers"]

    # Act
    answers = {path: fetch(path, headers={"Accept-Encoding": "gzip, zstd, br"}) for path in paths}

    # Assert
    for path, (status, headers, _wire) in answers.items():
        assert status == 200, (path, status)
        assert headers.get("Content-Encoding") is None, (path, dict(headers))
