#!/usr/bin/env python3
"""Two vault headers and one encrypted file made from `vault_format.md` alone, without any code of `vault-core`.

Argon2id and XChaCha20-Poly1305 come from the system's libsodium, BLAKE3 is written out below. The output is the
content of `known_header.rs` and `known_file.rs` in the tests of `src/vault-core/src`. AZ-4015 replaces this with the full vector file.
"""
import base64
import ctypes
import ctypes.util
import struct
import unicodedata

sodium = ctypes.CDLL(ctypes.util.find_library("sodium") or "libsodium.so.23")
assert sodium.sodium_init() >= 0


# --- BLAKE3 (one input, up to a few chunks; from the published specification) ---
IV = (0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A, 0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19)
ORDER = (2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8)
CHUNK_START, CHUNK_END, PARENT, ROOT, KEYED, DERIVE_CONTEXT, DERIVE_MATERIAL = (1 << i for i in range(7))
MASK = 0xFFFFFFFF


def compress(chaining, block, counter, length, flags):
    v = [*chaining, *IV[:4], counter & MASK, counter >> 32, length, flags]
    m = list(struct.unpack("<16I", block.ljust(64, b"\0")))

    def mix(a, b, c, d, x, y):
        for word, first, second in ((x, 16, 12), (y, 8, 7)):
            v[a] = (v[a] + v[b] + word) & MASK
            v[d] ^= v[a]
            v[d] = (v[d] >> first | v[d] << 32 - first) & MASK
            v[c] = (v[c] + v[d]) & MASK
            v[b] ^= v[c]
            v[b] = (v[b] >> second | v[b] << 32 - second) & MASK

    for _ in range(7):
        for i in range(4):
            mix(i, 4 + i, 8 + i, 12 + i, m[2 * i], m[2 * i + 1])
        for i in range(4):
            mix(i, 4 + (i + 1) % 4, 8 + (i + 2) % 4, 12 + (i + 3) % 4, m[8 + 2 * i], m[9 + 2 * i])
        m = [m[i] for i in ORDER]
    return tuple(v[i] ^ v[i + 8] for i in range(8))


def blake3(data, key=IV, mode=0):
    def node(part, number):
        """The last compression of the subtree over `part`: its inputs, so that the caller can add ROOT."""
        if len(part) <= 1024:
            blocks = [part[i:i + 64] for i in range(0, len(part), 64)] or [b""]
            chaining, flags = key, mode | CHUNK_START
            for block in blocks[:-1]:
                chaining, flags = compress(chaining, block, number, 64, flags), mode
            return chaining, blocks[-1], number, len(blocks[-1]), flags | CHUNK_END
        left = 1024
        while left * 2 < len(part):
            left *= 2
        words = compress(*node(part[:left], number)) + compress(*node(part[left:], number + left // 1024))
        return key, struct.pack("<16I", *words), 0, 64, mode | PARENT

    *inputs, flags = node(data, 0)
    return struct.pack("<8I", *compress(*inputs, flags | ROOT))


def keyed(key, message):
    return blake3(message, struct.unpack("<8I", key), KEYED)


def derive_key(context, material):
    return blake3(material, struct.unpack("<8I", blake3(context, mode=DERIVE_CONTEXT)), DERIVE_MATERIAL)


assert blake3(b"").hex() == "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"


# --- libsodium ---
def argon2id(passphrase, salt, m_cost_kib, t_cost):
    key = ctypes.create_string_buffer(32)
    ok = sodium.crypto_pwhash(
        key, ctypes.c_ulonglong(32), passphrase, ctypes.c_ulonglong(len(passphrase)), salt,
        ctypes.c_ulonglong(t_cost), ctypes.c_size_t(m_cost_kib * 1024), ctypes.c_int(2),
    )
    assert ok == 0
    return key.raw


def seal(key, nonce, associated_data, plaintext):
    out = ctypes.create_string_buffer(len(plaintext) + 16)
    ok = sodium.crypto_aead_xchacha20poly1305_ietf_encrypt(
        out, None, plaintext, ctypes.c_ulonglong(len(plaintext)), associated_data,
        ctypes.c_ulonglong(len(associated_data)), None, nonce, key,
    )
    assert ok == 0
    return nonce + out.raw


# --- `vault_format.md`, Vault header ---
def prepare(passphrase):
    spaced = "".join(" " if unicodedata.category(c) == "Zs" else c for c in passphrase)
    return unicodedata.normalize("NFC", spaced.strip(" \t\r\n")).encode()


class Replay:
    """Random bytes that count up: 00 01 02 ..."""

    def __init__(self, first):
        self.next = first

    def __call__(self, count):
        self.next += count
        return bytes(range(self.next - count, self.next))


def costs(params):
    return struct.pack(">III", *params)


def sealed(vault_key, body):
    assert len(body) == 525
    return body + keyed(derive_key(b"sunnycloud vault header seal v1", vault_key), body)


def create(passphrase, name, params, random):
    vault_id, vault_key, recovery_key, salt = random(16), random(32), random(32), random(16)
    nonces = [random(24) for _ in range(3)]
    binding = b"sunnycloud vault key wrap v1" + vault_id
    passphrase_key = argon2id(prepare(passphrase), salt, params[0], params[1])
    recovery_wrap_key = derive_key(b"sunnycloud vault recovery wrap v1", recovery_key)
    name_label = b"sunnycloud vault header name v1"
    padded = (bytes([len(name.encode())]) + name.encode()).ljust(256, b"\0")
    return vault_key, sealed(vault_key, b"".join([
        b"\x01", struct.pack(">Q", 1), vault_id, costs(params), salt,
        seal(passphrase_key, nonces[0], binding, vault_key),
        seal(recovery_wrap_key, nonces[1], binding, vault_key),
        seal(derive_key(name_label, vault_key), nonces[2], name_label + vault_id, padded),
        keyed(vault_key, b"sunnycloud vault commit v1" + vault_id),
    ]))


def rewrap(vault_key, header, passphrase, params, random):
    salt, nonce = random(16), random(24)
    vault_id = header[9:25]
    generation = struct.unpack(">Q", header[1:9])[0] + 1
    passphrase_key = argon2id(prepare(passphrase), salt, params[0], params[1])
    wrap = seal(passphrase_key, nonce, b"sunnycloud vault key wrap v1" + vault_id, vault_key)
    return sealed(vault_key, b"".join([
        header[:1], struct.pack(">Q", generation), vault_id, costs(params), salt, wrap, header[125:525],
    ]))


# --- `vault_format.md`, File envelope and Chunk stream ---
def encrypt_file(vault_key, vault_id, file_id, plaintext, chunk_size, random):
    file_key, prefix, nonce = random(32), random(19), random(24)
    sizes = struct.pack(">IQ", chunk_size, len(plaintext))
    binding = vault_id + file_id + bytes([1])
    envelope = bytes([1]) + file_id + sizes + prefix + seal(vault_key, nonce, binding, file_key)
    assert len(envelope) == 120
    parts = [plaintext[i:i + chunk_size] for i in range(0, len(plaintext), chunk_size)] or [b""]
    stream = b""
    for index, part in enumerate(parts):
        place = prefix + struct.pack(">IB", index, index == len(parts) - 1)
        stream += seal(file_key, place, binding + sizes, part)[24:]
    text = base64.urlsafe_b64encode(envelope).decode().rstrip("=")
    return f'{{"vault_envelope":"{text}"}}', stream


FIRST = "\N{NO-BREAK SPACE}qZ7!vR2#pL9@ \N{CYRILLIC SMALL LETTER I}\N{COMBINING BREVE} "
SECOND = "wK4$nT8&xB1%"
key, first = create(FIRST, "Папери", (65536, 3, 1), Replay(0))
second = rewrap(key, first, SECOND, (131072, 4, 1), Replay(0xA8))
assert len(first) == len(second) == 557


def rust(name, data):
    text = data.hex()
    lines = [f"    {text[i:i + 110]}\\" for i in range(0, len(text), 110)]
    lines[-1] = lines[-1][:-1] + '";'
    return f'const {name}: &str = "\\\n' + "\n".join(lines)


print(rust("CREATED", first))
print()
print(rust("REWRAPPED", second))

plaintext = bytes(i % 251 for i in range(65536 + 5))
envelope, stream = encrypt_file(key, first[9:25], bytes(range(0xD0, 0xE0)), plaintext, 65536, Replay(0))
print()
print("ENVELOPE", envelope)
print("STREAM", len(stream), "bytes, BLAKE3", blake3(stream).hex())
print("LAST CHUNK", stream[65552:].hex())
