"""AZ-4021 AC-6 (AC-20): only the API's public listener is behind Caddy, and the client cannot plant its own address.

The worker routes through Caddy are the public listener's 404 (IT-11-9 checks the same from the API's side); the ops
paths get the same 404 problem there, never the web app's index (registry/mount.rs keeps them out of the SPA fallback,
decision D16) and never the ops listener's answer; Caddy listens on no internal
port and routes no other host name; a forged `X-Forwarded-For` never becomes the address the API records. The test
stack trusts Caddy alone (`trusted_proxies` 172.29.11.2/32, its fixed address on `proxy`), and Caddy replaces the header
with its peer's address instead of appending to it, so the API records the client's real address, never the forged
one; the replacement itself is also checked in the adapted configuration (deploy/tests/check-caddyfile.sh)."""
import json
import socket
import urllib.parse

import pytest

from edgekit import public_host, tls_socket
from stackkit import Browser, Drive, edge, problem_without_request_id

INTERNAL_PORTS = [8081, 9090, 9091]
UNKNOWN = "/api/v1/no-such-route-az-4021"
# (method, path) of the worker listener's routes.
WORKER_ROUTES = [("PUT", "/api/v1/worker-jobs/status"), ("POST", "/api/v1/worker-jobs/claims")]
OPS_PATHS = ["/metrics", "/readyz", "/healthz"]
# What only the ops listener writes: Prometheus text, or the readiness document.
OPS_MARKERS = ("# HELP", "# TYPE", "sunnycloud_", '"ready"', '"checks"')
# Host names an attacker could send to reach the listeners Caddy does not route.
INTERNAL_HOSTS = [("api:8081", "PUT", "/api/v1/worker-jobs/status"), ("api:9090", "GET", "/readyz"),
                  ("api:9090", "GET", "/metrics"), ("127.0.0.1:9090", "GET", "/readyz"), ("api", "GET", "/healthz")]
FORGED_REQUESTER = "203.0.113.9"
FORGED_APPROVER = "198.51.100.23"


@pytest.mark.parametrize("port", INTERNAL_PORTS)
def test_caddy_listens_on_no_internal_port(port):
    # Arrange
    address = (public_host(), port)

    # Act
    with pytest.raises(OSError) as refused:
        socket.create_connection(address, timeout=5).close()

    # Assert
    assert isinstance(refused.value, (ConnectionRefusedError, TimeoutError)), repr(refused.value)


def test_worker_routes_through_caddy_are_the_public_listeners_404():
    # Arrange
    unknown_status, unknown_body = edge(UNKNOWN)

    # Act
    seen = {f"{method} {path}": edge(path, method=method, data=b"{}", headers={"Content-Type": "application/json"})
            for method, path in WORKER_ROUTES}

    # Assert
    assert unknown_status == 404
    expected = problem_without_request_id(unknown_body)
    assert {key: (status, problem_without_request_id(body)) for key, (status, body) in seen.items()} == {
        key: (404, expected) for key in seen}


def test_ops_paths_through_caddy_are_the_public_listeners_404_never_the_ops_listener():
    # Arrange
    unknown_status, unknown_body = edge(UNKNOWN)

    # Act
    seen = {path: edge(path) for path in OPS_PATHS}

    # Assert
    assert unknown_status == 404
    expected = problem_without_request_id(unknown_body)
    assert {path: (status, problem_without_request_id(body)) for path, (status, body) in seen.items()} == {
        path: (404, expected) for path in OPS_PATHS}
    assert not {path: marker for path, (_, body) in seen.items() for marker in OPS_MARKERS if marker in body}


@pytest.mark.parametrize("host,method,path", INTERNAL_HOSTS)
def test_a_host_name_of_an_internal_listener_is_not_routed(host, method, path):
    # Arrange
    request = f"{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".encode()

    # Act
    with tls_socket(alpn=("http/1.1",)) as tls:
        tls.sendall(request)
        answer = b"".join(iter(lambda: tls.recv(65536), b"")).decode("latin-1")

    # Assert
    head, _, body = answer.partition("\r\n\r\n")
    names = {line.split(":", 1)[0].lower() for line in head.split("\r\n")[1:]}
    assert body == "" and not names & {"x-request-id", "strict-transport-security", "content-type"}, answer


def test_a_forged_x_forwarded_for_is_never_the_address_the_api_records(owner):
    # Arrange
    browser, _, _ = owner
    requester = Browser()

    # Act
    status, grant = requester.api("/api/v1/device-grants", "POST", {"device_name": "edge-xff", "platform": "linux"},
                                  {"X-Forwarded-For": FORGED_REQUESTER})
    lookup = Drive(browser).ok(200, f"/api/v1/device-grants?user_code={urllib.parse.quote(grant['user_code'])}",
                               headers={"X-Forwarded-For": FORGED_APPROVER})

    # Assert
    assert status == 200, grant
    addresses = {lookup["requester_ip"], lookup["approver_ip"]}
    assert len(addresses) == 1, f"one client, two recorded addresses: {json.dumps(lookup)}"
    assert not addresses & {FORGED_REQUESTER, FORGED_APPROVER}, lookup
