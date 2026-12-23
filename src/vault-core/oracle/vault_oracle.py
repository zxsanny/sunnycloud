#!/usr/bin/env python3
"""The second implementation of the vault format: written from `vault_format.md`, without any code of `vault-core`.

It makes `vectors/vault-v1.json`, which every build of the crate has to reproduce byte for byte. Argon2id and
XChaCha20-Poly1305 come from the system's libsodium; BLAKE3 is written out below. Random bytes are not random here:
they count up, and the file lists them.

    vault_oracle.py            compare the committed file with what this makes (the CI gate)
    vault_oracle.py --write    write the file; only together with a new version of the format
    vault_oracle.py --keys     the keys that `tests/wiping.rs` searches for
"""
import base64
import ctypes
import ctypes.util
import hashlib
import json
import pathlib
import struct
import sys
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


class Random:
    """Random bytes that count up from `first`, as the vector file lists them."""

    def __init__(self, first):
        self.taken = bytes()
        self.first = first

    def __call__(self, count):
        start = self.first + len(self.taken)
        self.taken += bytes(byte & 0xFF for byte in range(start, start + count))
        return self.taken[-count:]


def costs(params):
    return struct.pack(">III", *params)


def sealed(vault_key, body):
    assert len(body) == 525
    return body + keyed(derive_key(b"sunnycloud vault header seal v1", vault_key), body)


def recovery_text(recovery_key):
    number = int.from_bytes(recovery_key + keyed(recovery_key, b"sunnycloud vault recovery check v1")[:3], "big")
    symbols = "".join("0123456789ABCDEFGHJKMNPQRSTVWXYZ"[number >> 5 * place & 31] for place in reversed(range(56)))
    return "-".join(symbols[at:at + 4] for at in range(0, 56, 4))


def create(passphrase, name, params, random):
    vault_id, vault_key, recovery_key, salt = random(16), random(32), random(32), random(16)
    nonces = [random(24) for _ in range(3)]
    binding = b"sunnycloud vault key wrap v1" + vault_id
    passphrase_key = argon2id(prepare(passphrase), salt, params[0], params[1])
    recovery_wrap_key = derive_key(b"sunnycloud vault recovery wrap v1", recovery_key)
    name_label = b"sunnycloud vault header name v1"
    padded = (bytes([len(name.encode())]) + name.encode()).ljust(256, b"\0")
    return vault_key, recovery_text(recovery_key), sealed(vault_key, b"".join([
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


# --- `vault_format.md`, Encrypted names ---
def spelling(name, room):
    """The name as typed, or composed when only that fits."""
    return name if len(name.encode()) <= room else unicodedata.normalize("NFC", name)


def seal_name(version, vault_key, vault_id, file_id, name, random):
    label = b"folder name" if file_id is None else b"file name"
    length_len, room = {1: (1, 104), 2: (2, 1024)}[version]
    text = spelling(name, room).encode()
    content = (file_id or bytes(16)) + len(text).to_bytes(length_len, "big") + text.ljust(room, b"\0")
    assert len(content) == 16 + length_len + room
    key = derive_key(b"sunnycloud vault names v%d" % version, vault_key)
    return base64.urlsafe_b64encode(bytes([version]) + seal(key, random(24), label + vault_id, content)).decode()


# --- The vectors ---
MIB = 1 << 20
FIRST = "\N{NO-BREAK SPACE}qZ7!vR2#pL9@ \N{CYRILLIC SMALL LETTER I}\N{COMBINING BREVE} "
SECOND = "wK4$nT8&xB1%"
FILE_ID = bytes(range(0xD0, 0xE0))
NAMES = (
    ("a file", FILE_ID, "Звіт 2026.pdf"),
    ("the longest name of version 1", FILE_ID, "Протокол засідання наукової ради від 16 грудня 2026 р. (2026).pdf"),
    ("a folder", None, "Папери"),
)
LONG_NAMES = (
    ("the longest name", FILE_ID, "\N{CAMERA}" * 252 + ".jpg"),
    ("a name that only fits composed", FILE_ID, "e\N{COMBINING DOT BELOW}\N{COMBINING CIRCUMFLEX ACCENT}" * 256),
    ("the longest folder name", None, "Ї" * 256),
)
# Name, plaintext length, chunk size. The plaintext is the bytes `i % 251`.
FILES = (
    ("empty", 0, 64 * 1024),
    ("one full chunk", 64 * 1024, 64 * 1024),
    ("three chunks of 64 KiB, the last one shorter", 150_000, 64 * 1024),
    ("three chunks of 4 MiB, the last one of one byte", 8 * MIB + 1, 4 * MIB),
)


def vectors():
    salts = bytes(range(16)), bytes(range(0xF0, 0x100))
    keys = [
        {"name": name, "passphrase": passphrase, "salt": salt.hex(), "m_cost_kib": m, "t_cost": t, "p_cost": 1,
         "key": argon2id(prepare(passphrase), salt, m, t).hex()}
        for name, passphrase, salt, m, t in (
            ("the default costs", FIRST, salts[0], 65536, 3),
            ("the most memory of a new vault", SECOND, salts[1], 131072, 4),
        )
    ]
    random, changed_random = Random(0), Random(0xA8)
    vault_key, recovery_key, header = create(FIRST, "Папери", (65536, 3, 1), random)
    changed = rewrap(vault_key, header, SECOND, (131072, 4, 1), changed_random)
    assert len(header) == len(changed) == 557
    vault_id = header[9:25]

    files = []
    for name, length, chunk_size in FILES:
        plaintext = (bytes(range(251)) * (length // 251 + 1))[:length]
        file_random = Random(length)
        client_meta, stream = encrypt_file(vault_key, vault_id, FILE_ID, plaintext, chunk_size, file_random)
        files.append({
            "name": name, "plaintext_len": length, "chunk_size": chunk_size, "random": file_random.taken.hex(),
            "client_meta": client_meta, "ciphertext_sha256": hashlib.sha256(stream).hexdigest(),
            "last_tag": stream[-16:].hex(),
        })

    def names(version, length, entries):
        made = []
        for name, file_id, text in entries:
            name_random = Random(0x40)
            sealed_text = seal_name(version, vault_key, vault_id, file_id, text, name_random)
            assert len(sealed_text) == length
            made.append({"name": name, "text": text, "opened": spelling(text, 1024), "folder": file_id is None,
                         "random": name_random.taken.hex(), "sealed": sealed_text})
        return made

    return {
        "format_version": 1,
        "passphrase_keys": keys,
        "vault": {
            "name": "a new vault", "passphrase": FIRST, "vault_name": "Папери", "m_cost_kib": 65536, "t_cost": 3,
            "random": random.taken.hex(), "recovery_key": recovery_key, "header": header.hex(),
        },
        "changed_vault": {
            "name": "the vault after a passphrase change", "passphrase": SECOND, "m_cost_kib": 131072, "t_cost": 4,
            "random": changed_random.taken.hex(), "header": changed.hex(),
        },
        "file_id": FILE_ID.hex(),
        "files": files,
        "names_v1": names(1, 216, NAMES),
        "names": names(2, 1444, NAMES + LONG_NAMES),
    }


# --- The keys that `tests/wiping.rs` searches for ---
def wiping_keys():
    """Each key with every byte XORed with 0xA5: the test must not hold a key itself, or it would find its own copy."""

    def random(first, count):
        return bytes(((n * 167 ^ n >> 4) + 61) & 0xFF for n in range(first, first + count))

    def subkey(key, nonce):
        """The key that XChaCha20 derives from a key and the first 16 bytes of a nonce."""
        out = ctypes.create_string_buffer(32)
        assert sodium.crypto_core_hchacha20(out, nonce[:16], key, None) == 0
        return out.raw

    # The order of the random bytes is that of `vault_format.md`: a vault of 200 bytes, then a file of 91.
    vault_key, recovery_key, salt = random(16, 32), random(48, 32), random(80, 16)
    file_key, prefix = random(184, 32), random(216, 19)
    names_key = derive_key(b"sunnycloud vault names v2", vault_key)
    passphrase = "correct horse battery staple wagon"
    keys = {
        "CONTROL": random(1000, 32),
        "VAULT_KEY": vault_key,
        "FILE_KEY": file_key,
        "RECOVERY_KEY": recovery_key,
        "PASSPHRASE_KEY": argon2id(prepare(passphrase), salt, 65536, 3),
        "RECOVERY_WRAPPING_KEY": derive_key(b"sunnycloud vault recovery wrap v1", recovery_key),
        "SEAL_KEY": derive_key(b"sunnycloud vault header seal v1", vault_key),
        "FILE_CIPHER_KEY": subkey(file_key, prefix),
        "WRAP_CIPHER_KEY": subkey(vault_key, random(235, 24)),
        "NAMES_KEY": names_key,
        "NAME_CIPHER_KEY": subkey(names_key, random(400, 24)),
    }
    return "".join(f"{name} {bytes(byte ^ 0xA5 for byte in key).hex()}\n" for name, key in keys.items())


def main(arguments):
    path = pathlib.Path(__file__).resolve().parent.parent / "vectors" / "vault-v1.json"
    if arguments == ["--keys"]:
        sys.stdout.write(wiping_keys())
        return 0
    made = json.dumps(vectors(), indent=1) + "\n"
    if arguments == ["--write"]:
        path.parent.mkdir(exist_ok=True)
        path.write_text(made)
        return 0
    if arguments:
        sys.exit(__doc__)
    if path.read_text() != made:
        print(f"{path} is not what the written format gives", file=sys.stderr)
        return 1
    print("the vector file is what the written format gives")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
