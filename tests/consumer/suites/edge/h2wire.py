"""A minimal HTTP/2 client over TLS (RFC 9113), standard library only: the consumer image carries no HTTP/2 library and
the edge suite must show that a large transfer through Caddy runs on HTTP/2 over TLS 1.3 (AZ-4021 AC-5).

One connection, one request at a time. Request fields are HPACK literals without indexing and without Huffman coding.
The client announces a header table of 0 bytes, so the server never indexes a field, and it decodes only the first
field of a response, `:status` (pseudo-header fields come first, RFC 9113 section 8.3); the other response fields are
not read. Flow control is honoured in both directions."""
import socket
import ssl

PREFACE = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n"
DATA, HEADERS, RST_STREAM, SETTINGS, PING, GOAWAY, WINDOW_UPDATE, CONTINUATION = 0x0, 0x1, 0x3, 0x4, 0x6, 0x7, 0x8, 0x9
END_STREAM, ACK, END_HEADERS, PADDED, PRIORITY = 0x1, 0x1, 0x4, 0x8, 0x20
HEADER_TABLE_SIZE, ENABLE_PUSH, INITIAL_WINDOW_SIZE, MAX_FRAME_SIZE = 0x1, 0x2, 0x4, 0x5
DEFAULT_WINDOW = 65535
MAX_WINDOW = 2**31 - 1
OWN_MAX_FRAME = 1 << 20
# A WINDOW_UPDATE is sent once this much of the receive window is used, for the stream and for the connection.
REFILL_AT = 256 * 1024 * 1024
# The static table entries 8 to 14 are `:status` with 200, 204, 206, 304, 400, 404, 500 (RFC 7541 appendix A).
STATIC_STATUS = {8: 200, 9: 204, 10: 206, 11: 304, 12: 400, 13: 404, 14: 500}
# Huffman codes of the ten digits (RFC 7541 appendix B): a status value is three of them.
DIGIT_CODES = {"00000": "0", "00001": "1", "00010": "2", "011001": "3", "011010": "4", "011011": "5", "011100": "6",
               "011101": "7", "011110": "8", "011111": "9"}


class H2Error(Exception):
    """The peer broke the connection or answered with something this client does not read."""


def _hpack_int(value, prefix_bits, flags=0):
    limit = (1 << prefix_bits) - 1
    if value < limit:
        return bytes([flags | value])
    out = [flags | limit]
    value -= limit
    while value >= 128:
        out.append((value & 127) | 128)
        value >>= 7
    out.append(value)
    return bytes(out)


def _read_int(block, at, prefix_bits):
    limit = (1 << prefix_bits) - 1
    value = block[at] & limit
    at += 1
    if value < limit:
        return value, at
    shift = 0
    while True:
        byte = block[at]
        at += 1
        value += (byte & 127) << shift
        shift += 7
        if not byte & 128:
            return value, at


def _literal(name, value):
    """A field as a literal without indexing, new name, no Huffman (RFC 7541 section 6.2.2)."""
    name, value = name.encode("ascii"), value.encode("latin-1")
    return b"\x00" + _hpack_int(len(name), 7) + name + _hpack_int(len(value), 7) + value


def _huffman_digits(raw):
    bits = "".join(f"{byte:08b}" for byte in raw)
    out, code = [], ""
    for bit in bits:
        code += bit
        if code in DIGIT_CODES:
            out.append(DIGIT_CODES[code])
            code = ""
    if len(code) > 7 or code.strip("1"):
        raise H2Error(f"`:status` value is not three Huffman-coded digits: {raw.hex()}")
    return "".join(out)


def status_of(block):
    """The `:status` of a response header block: its first field after any dynamic table size update."""
    at = 0
    while block[at] & 0xE0 == 0x20:
        _, at = _read_int(block, at, 5)
    first = block[at]
    if first & 0x80:
        index, _ = _read_int(block, at, 7)
        if index not in STATIC_STATUS:
            raise H2Error(f"the first response field is static entry {index}, not `:status`")
        return STATIC_STATUS[index]
    index, at = _read_int(block, at, 6 if first & 0x40 else 4)
    if index not in STATIC_STATUS:
        raise H2Error(f"the first response field names entry {index}, not `:status`")
    huffman = block[at] & 0x80
    length, at = _read_int(block, at, 7)
    raw = block[at:at + length]
    return int(_huffman_digits(raw) if huffman else raw.decode("ascii"))


class Connection:
    """One TLS connection that must negotiate `h2`. `tls_version` and `alpn` are what the handshake gave."""

    def __init__(self, host, port=443, timeout=120):
        context = ssl.create_default_context()
        context.set_alpn_protocols(["h2"])
        raw = socket.create_connection((host, port), timeout=timeout)
        self.sock = context.wrap_socket(raw, server_hostname=host)
        self.tls_version = self.sock.version()
        self.alpn = self.sock.selected_alpn_protocol()
        if self.alpn != "h2":
            self.sock.close()
            raise H2Error(f"ALPN gave {self.alpn!r}, not h2")
        self.reader = self.sock.makefile("rb", buffering=1 << 20)
        self.authority = host
        self.next_stream = 1
        self.send_window = DEFAULT_WINDOW
        self.peer_initial_window = DEFAULT_WINDOW
        self.peer_max_frame = 16384
        self.unacked_connection = 0
        self.requests = 0
        settings = b"".join(key.to_bytes(2, "big") + value.to_bytes(4, "big") for key, value in (
            (HEADER_TABLE_SIZE, 0), (ENABLE_PUSH, 0), (INITIAL_WINDOW_SIZE, MAX_WINDOW), (MAX_FRAME_SIZE, OWN_MAX_FRAME)))
        self.sock.sendall(PREFACE + self._frame(SETTINGS, 0, 0, settings)
                          + self._frame(WINDOW_UPDATE, 0, 0, (MAX_WINDOW - DEFAULT_WINDOW).to_bytes(4, "big")))

    def close(self):
        self.reader.close()
        self.sock.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    @staticmethod
    def _frame(kind, flags, stream, payload):
        return len(payload).to_bytes(3, "big") + bytes([kind, flags]) + stream.to_bytes(4, "big") + bytes(payload)

    def _exact(self, count):
        data = self.reader.read(count)
        if data is None or len(data) != count:
            raise H2Error("the server closed the connection")
        return data

    def _next_frame(self):
        head = self._exact(9)
        length = int.from_bytes(head[:3], "big")
        return head[3], head[4], int.from_bytes(head[5:9], "big") & 0x7FFFFFFF, self._exact(length)

    def request(self, method, path, headers=None, body=b"", sink=None):
        """`(status, body bytes)` of one request on a new stream. `sink`, when given, receives each piece of the
        response body instead (the returned body is then empty), so a large download is never held in memory."""
        stream = self.next_stream
        self.next_stream += 2
        self.requests += 1
        fields = [(":method", method), (":scheme", "https"), (":authority", self.authority), (":path", path)]
        fields += [(name.lower(), value) for name, value in (headers or {}).items()]
        if body or method in ("PUT", "POST"):
            fields.append(("content-length", str(len(body))))
        block = b"".join(_literal(name, value) for name, value in fields)
        if len(block) > self.peer_max_frame:
            raise H2Error("the request fields do not fit one frame")
        self.sock.sendall(self._frame(HEADERS, END_HEADERS | (0 if body else END_STREAM), stream, block))
        state = {"window": self.peer_initial_window, "status": None, "body": [], "done": False, "unacked": 0,
                 "block": b"", "sink": sink, "stream": stream}
        view, sent = memoryview(body), 0
        while sent < len(body) and not state["done"]:
            room = min(self.send_window, state["window"], self.peer_max_frame, len(body) - sent)
            if room <= 0:
                self._handle(self._next_frame(), state)
                continue
            last = sent + room == len(body)
            self.sock.sendall(self._frame(DATA, END_STREAM if last else 0, stream, view[sent:sent + room]))
            sent += room
            self.send_window -= room
            state["window"] -= room
        while not state["done"]:
            self._handle(self._next_frame(), state)
        if state["status"] is None:
            raise H2Error(f"stream {stream} ended without a response header block")
        return state["status"], b"".join(state["body"])

    def _handle(self, frame, state):
        kind, flags, stream, payload = frame
        if kind == SETTINGS:
            if not flags & ACK:
                self._apply_settings(payload, state)
                self.sock.sendall(self._frame(SETTINGS, ACK, 0, b""))
        elif kind == PING:
            if not flags & ACK:
                self.sock.sendall(self._frame(PING, ACK, 0, payload))
        elif kind == WINDOW_UPDATE:
            increment = int.from_bytes(payload[:4], "big") & 0x7FFFFFFF
            if stream == 0:
                self.send_window += increment
            elif stream == state["stream"]:
                state["window"] += increment
        elif kind == GOAWAY:
            code = int.from_bytes(payload[4:8], "big")
            raise H2Error(f"GOAWAY error {code}: {payload[8:]!r}")
        elif stream != state["stream"]:
            return
        elif kind == RST_STREAM:
            if state["status"] is None:
                raise H2Error(f"stream {stream} reset with error {int.from_bytes(payload[:4], 'big')}")
            state["done"] = True
        elif kind in (HEADERS, CONTINUATION):
            self._header_piece(kind, flags, payload, state)
        elif kind == DATA:
            self._data(flags, payload, state)

    def _apply_settings(self, payload, state):
        for at in range(0, len(payload), 6):
            key, value = int.from_bytes(payload[at:at + 2], "big"), int.from_bytes(payload[at + 2:at + 6], "big")
            if key == INITIAL_WINDOW_SIZE:
                state["window"] += value - self.peer_initial_window
                self.peer_initial_window = value
            elif key == MAX_FRAME_SIZE:
                self.peer_max_frame = value

    def _header_piece(self, kind, flags, payload, state):
        if kind == HEADERS:
            at, end = 0, len(payload)
            if flags & PADDED:
                at, end = 1, len(payload) - payload[0]
            if flags & PRIORITY:
                at += 5
            state["block"] = payload[at:end]
            state["end_stream"] = bool(flags & END_STREAM)
        else:
            state["block"] += payload
        if flags & END_HEADERS:
            if state["status"] is None:
                state["status"] = status_of(state["block"])
            # A 1xx answer is followed by the final header block; trailers end the stream.
            if 100 <= state["status"] < 200:
                state["status"] = None
            if state.get("end_stream"):
                state["done"] = True

    def _data(self, flags, payload, state):
        at, end = 0, len(payload)
        if flags & PADDED:
            at, end = 1, len(payload) - payload[0]
        piece = payload[at:end]
        if state["sink"] is not None:
            state["sink"](piece)
        else:
            state["body"].append(piece)
        state["unacked"] += len(payload)
        self.unacked_connection += len(payload)
        refill = b""
        if state["unacked"] >= REFILL_AT and not flags & END_STREAM:
            refill += self._frame(WINDOW_UPDATE, 0, state["stream"], state["unacked"].to_bytes(4, "big"))
            state["unacked"] = 0
        if self.unacked_connection >= REFILL_AT:
            refill += self._frame(WINDOW_UPDATE, 0, 0, self.unacked_connection.to_bytes(4, "big"))
            self.unacked_connection = 0
        if refill:
            self.sock.sendall(refill)
        if flags & END_STREAM:
            state["done"] = True
