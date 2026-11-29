"""AZ-4021 AC-4 (NFT-SEC-11 steps 1, 2 and 4; AC-54, RESTRICT-11): the release Caddyfile's transport at the edge.

TLS 1.3 only with ALPN `h2` and no HTTP/3; port 80 only redirects; HSTS and `nosniff` are the API's, so every answer
of the API through Caddy carries each exactly once (the edge does not add a second copy)."""
import socket
import ssl

import pytest

from edgekit import HSTS_MIN_AGE, fetch, hsts_max_age, one_value, public_host, tls_socket
from stackkit import Browser

OLD_VERSIONS = {"TLS 1.2": ssl.TLSVersion.TLSv1_2, "TLS 1.1": ssl.TLSVersion.TLSv1_1, "TLS 1.0": ssl.TLSVersion.TLSv1}
# 20 answers of the API: web app paths, API reads, refusals and errors (200, 401, 404 and others).
ROUTES = [
    ("GET", "/"), ("GET", "/files/a/b"), ("GET", "/s/edge-token-0123456789"), ("GET", "/device"),
    ("GET", "/assets/edge-probe.js"), ("GET", "/api/v1/server-info"), ("HEAD", "/api/v1/server-info"),
    ("GET", "/api/v1/auth/providers"), ("GET", "/api/v1/openapi.json"), ("GET", "/api/v1/accounts/me"),
    ("GET", "/api/v1/nodes/root"), ("GET", "/api/v1/shares"), ("POST", "/api/v1/shares"), ("GET", "/api"),
    ("GET", "/api/v1/no-such-route"), ("GET", "/api/v1/public-shares/edge-no-such-token"), ("DELETE", "/api/v1/server-info"),
    ("PUT", "/api/v1/worker-jobs/status"), ("GET", "/metrics"), ("GET", "/readyz"),
]


def test_tls_1_3_is_negotiated_with_alpn_h2():
    # Arrange
    alpn = ("h2", "http/1.1")

    # Act
    with tls_socket(alpn) as tls:
        negotiated = (tls.version(), tls.selected_alpn_protocol())

    # Assert
    assert negotiated == ("TLSv1.3", "h2")


@pytest.mark.filterwarnings("ignore::DeprecationWarning")
@pytest.mark.parametrize("name", list(OLD_VERSIONS))
def test_an_older_tls_version_is_refused_by_the_server(name):
    # Arrange
    version = OLD_VERSIONS[name]

    # Act
    with pytest.raises(ssl.SSLError) as refused:
        tls_socket(version=version).close()

    # Assert
    # The alert comes from the server: a client that could not offer the version fails with another reason.
    assert refused.value.reason == "TLSV1_ALERT_PROTOCOL_VERSION", str(refused.value)


def test_port_80_answers_only_a_redirect_to_https_with_no_api_content():
    # Arrange
    paths = ["/api/v1/server-info", "/", "/api/v1/accounts/me"]

    # Act
    answers = {}
    for path in paths:
        with socket.create_connection((public_host(), 80), timeout=10) as plain:
            plain.sendall(f"GET {path} HTTP/1.1\r\nHost: {public_host()}\r\nConnection: close\r\n\r\n".encode())
            answers[path] = b"".join(iter(lambda: plain.recv(65536), b"")).decode("latin-1")

    # Assert
    for path, text in answers.items():
        head, _, body = text.partition("\r\n\r\n")
        lines = head.split("\r\n")
        fields = {line.split(":", 1)[0].lower(): line.split(":", 1)[1].strip() for line in lines[1:]}
        assert lines[0].split()[1] in ("301", "308"), lines[0]
        assert fields.get("location") == f"https://{public_host()}{path}", fields
        assert body == "" and "x-request-id" not in fields and "strict-transport-security" not in fields, text


def test_every_api_answer_carries_hsts_of_a_year_and_nosniff_once_and_no_h3():
    # Arrange
    browser = Browser()

    # Act
    answers = {f"{method} {path}": fetch(path, method, browser)[:2] for method, path in ROUTES}

    # Assert
    statuses = {status for status, _ in answers.values()}
    assert {200, 401, 404} <= statuses, statuses
    hsts = {key: hsts_max_age(one_value(message, "Strict-Transport-Security")) for key, (_, message) in answers.items()}
    assert all(age is not None and age >= HSTS_MIN_AGE for age in hsts.values()), hsts
    nosniff = {key: one_value(message, "X-Content-Type-Options") for key, (_, message) in answers.items()}
    assert nosniff == {key: "nosniff" for key in answers}, nosniff
    alt_svc = {key: message.get_all("Alt-Svc") for key, (_, message) in answers.items() if message.get_all("Alt-Svc")}
    assert not [key for key, values in alt_svc.items() if "h3" in " ".join(values)], alt_svc
