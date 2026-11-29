"""AZ-4021 AC-5 (FT-P-69 step 3, FT-P-05 step 3; AC-22, AC-2): large bodies pass the release Caddyfile on HTTP/2 over
TLS 1.3 without a 413: a 2 MiB block, and a 5 GiB file uploaded block by block and downloaded in one answer, hash-equal.

The transfer runs on one HTTP/2 connection (`h2wire`, the consumer image has no HTTP/2 library). The bytes are made
on the fly from a seeded BLAKE3 stream, so nothing lands on the consumer's disk. The bound on the proxy container's
disk growth (at most 100 MB) needs a reading of Caddy's container that e2e-ctl does not offer: NOT-RUN here."""
import json
import uuid

import pytest
from blake3 import blake3

from blockkit import BLOCK_SIZE, file_hash
from edgekit import base_url, public_host
from h2wire import Connection

LARGE_SIZE = 5 * 1024**3
SEED = "sunnycloud e2e edge az-4021 5 GiB"


def writes(browser):
    return {"cookie": browser.cookie_header(), "origin": base_url()}


def json_call(connection, browser, method, path, body, expected):
    headers = {**writes(browser), "content-type": "application/json"}
    status, answer = connection.request(method, path, headers, json.dumps(body).encode())
    assert status == expected, f"{method} {path}: {status} {answer[:400]!r}"
    return json.loads(answer)


class BlockCheck:
    """A download sink: cuts the body into 2 MiB blocks and hashes each, one block in memory at a time."""

    def __init__(self):
        self.pending = bytearray()
        self.hashes = []
        self.size = 0

    def __call__(self, piece):
        self.size += len(piece)
        self.pending += piece
        while len(self.pending) >= BLOCK_SIZE:
            self.hashes.append(blake3(self.pending[:BLOCK_SIZE]).digest())
            del self.pending[:BLOCK_SIZE]

    def finish(self):
        if self.pending:
            self.hashes.append(blake3(self.pending).digest())
            self.pending.clear()
        return self.hashes


def test_a_2_mib_block_passes_on_http2_over_tls_1_3_without_413(owner):
    # Arrange
    browser, _, _ = owner
    block = blake3(derive_key_context=SEED).digest(BLOCK_SIZE)
    headers = {**writes(browser), "content-type": "application/octet-stream", "x-blake3": blake3(block).hexdigest()}

    # Act
    with Connection(public_host()) as connection:
        status, answer = connection.request("PUT", f"/api/v1/staged-uploads/{uuid.uuid4()}", headers, block)
        negotiated = (connection.alpn, connection.tls_version)

    # Assert
    assert negotiated == ("h2", "TLSv1.3")
    assert status == 200, f"{status} {answer[:400]!r}"


def test_a_5_gib_file_goes_up_and_comes_back_hash_equal_on_one_http2_connection_over_tls_1_3(owner):
    # Arrange
    browser, _, root = owner
    stream = blake3(derive_key_context=SEED)
    count = LARGE_SIZE // BLOCK_SIZE
    name = "edge-5gib.bin"
    check = BlockCheck()

    # Act
    with Connection(public_host()) as connection:
        started = json_call(connection, browser, "POST", "/api/v1/uploads", {
            "parent_id": root, "name": name, "declared_size": LARGE_SIZE, "client_key": str(uuid.uuid4())}, 200)
        needed, hashes, block_statuses = set(started["need_blocks"]), [], {}
        for index in range(count):
            block = stream.digest(BLOCK_SIZE, seek=index * BLOCK_SIZE)
            digest = blake3(block).digest()
            hashes.append(digest)
            if index in needed:
                headers = {**writes(browser), "content-type": "application/octet-stream", "x-blake3": digest.hex()}
                status, _ = connection.request("PUT", f"/api/v1/uploads/{started['upload_id']}/blocks/{index}", headers, block)
                block_statuses[status] = block_statuses.get(status, 0) + 1
        committed = json_call(connection, browser, "POST", "/api/v1/commits", {
            "upload_id": started["upload_id"], "parent_id": root, "name": name,
            "blocklist": [digest.hex() for digest in hashes]}, 200)
        download_status, _ = connection.request("GET", f"/api/v1/nodes/{committed['node_id']}/content",
                                                {"cookie": browser.cookie_header()}, sink=check)
        negotiated = (connection.alpn, connection.tls_version, connection.requests)

    # Assert
    assert (started["outcome"], started["block_size"], len(needed)) == ("session", BLOCK_SIZE, count), started
    assert block_statuses == {204: count}, block_statuses
    assert committed["outcome"] == "published", committed
    assert (download_status, check.size) == (200, LARGE_SIZE)
    assert file_hash(check.finish()) == file_hash(hashes)
    assert negotiated == ("h2", "TLSv1.3", count + 3)


@pytest.mark.not_run("NO-SERVICE", "e2e-ctl has no action that reads the caddy container's disk use (writable layer, "
                     "/data, /config), so the 100 MB bound of FT-P-69 step 3 is measured from the host for AZ-4021")
def test_the_proxy_container_grows_by_at_most_100_mb_during_the_5_gib_transfer():
    raise AssertionError("must not run: the not_run marker skips this test")
