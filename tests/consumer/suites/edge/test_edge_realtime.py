"""AZ-4021: the realtime WebSocket (`GET /api/v1/realtime`, contracts/11_http_api/realtime.md) works through the release
Caddyfile. Its route goes to the API over HTTP/1.1, because the h2c upstream of every other `/api` request cannot
carry an HTTP/1.1 Upgrade; after the 101 the server's first frame (`Hello`, binary) reaches the client unbuffered."""
import base64
import hashlib
import os

from edgekit import base_url, public_host, tls_socket

WEBSOCKET_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
BINARY = 0x2
CLOSE_NORMAL = b"\x88\x82" + b"\x00\x00\x00\x00" + (1000).to_bytes(2, "big")  # masked with a zero key


def read_head(tls):
    data = b""
    while b"\r\n\r\n" not in data:
        piece = tls.recv(4096)
        if not piece:
            break
        data += piece
    head, _, rest = data.partition(b"\r\n\r\n")
    return head.decode("latin-1"), rest


def test_a_websocket_handshake_through_caddy_upgrades_and_the_first_frame_arrives(owner):
    # Arrange
    browser, _, _ = owner
    key = base64.b64encode(os.urandom(16)).decode()
    request = (f"GET /api/v1/realtime HTTP/1.1\r\nHost: {public_host()}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
               f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nOrigin: {base_url()}\r\n"
               f"Cookie: {browser.cookie_header()}\r\n\r\n").encode()

    # Act
    with tls_socket(alpn=("http/1.1",)) as tls:
        tls.sendall(request)
        head, rest = read_head(tls)
        while head.startswith("HTTP/1.1 101") and len(rest) < 2:
            piece = tls.recv(4096)
            if not piece:
                raise AssertionError(f"the connection closed before the first frame: {head!r}")
            rest += piece
        tls.sendall(CLOSE_NORMAL)

    # Assert
    lines = head.split("\r\n")
    fields = {line.split(":", 1)[0].lower(): line.split(":", 1)[1].strip() for line in lines[1:]}
    accept = base64.b64encode(hashlib.sha1((key + WEBSOCKET_GUID).encode()).digest()).decode()
    assert lines[0].split()[1] == "101", head
    assert fields.get("sec-websocket-accept") == accept, head
    assert (rest[0] & 0x80, rest[0] & 0x0F) == (0x80, BINARY), f"first frame byte {rest[0]:#04x}"
