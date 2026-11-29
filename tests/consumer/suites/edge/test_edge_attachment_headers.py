"""AZ-4021 AC-2 (AC-47; IT-11-14 expectations through Caddy, NFT-SEC-19 steps 2 and 3): a stored file keeps the
headers the API gives it. An HTML file is an attachment with `Content-Security-Policy: sandbox` and `nosniff`; a PNG
is inline; the edge adds no second policy to either, because `/api` answers are not the web app's."""
import struct
import zlib

from edgekit import fetch

HTML = b"<!doctype html><html><body><script>document.title='edge'</script></body></html>"


def png_1x1():
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(b"\x00\xff\x00\x00")) + chunk(b"IEND", b"")


def content(owner, name, data):
    browser, drive, root = owner
    node = drive.upload(root, name, data)["node_id"]
    return fetch(f"/api/v1/nodes/{node}/content", browser=browser)


def test_an_html_download_keeps_the_sandbox_policy_attachment_and_nosniff_and_gains_no_second_policy(owner):
    # Arrange
    data = HTML

    # Act
    status, headers, body = content(owner, "page.html", data)

    # Assert
    assert (status, body) == (200, data)
    assert headers.get_all("Content-Security-Policy") == ["sandbox"], headers.get_all("Content-Security-Policy")
    assert (headers.get("Content-Disposition") or "").startswith("attachment"), headers.get("Content-Disposition")
    assert headers.get_all("X-Content-Type-Options") == ["nosniff"]
    assert headers.get_content_type() == "application/octet-stream"


def test_an_inline_png_has_no_policy_from_the_edge(owner):
    # Arrange
    data = png_1x1()

    # Act
    status, headers, body = content(owner, "dot.png", data)

    # Assert
    assert (status, body) == (200, data)
    assert (headers.get("Content-Disposition"), headers.get_content_type()) == ("inline", "image/png")
    assert headers.get_all("Content-Security-Policy") is None, headers.get_all("Content-Security-Policy")
    assert headers.get_all("X-Content-Type-Options") == ["nosniff"]
