#!/usr/bin/env python3
"""The keys that `src/vault-core/tests/wiping.rs` searches for, computed without any code of `vault-core`.

The test feeds the crate known random bytes, so every key follows from them and from `vault_format.md`. Each key is
printed with every byte XORed with MASK: the test must not hold a key itself, or it would find its own copy.
"""
import contextlib
import ctypes
import importlib.util
import io
import pathlib

spec = importlib.util.spec_from_file_location("known", pathlib.Path(__file__).with_name("AZ-4010_known_vault.py"))
known = importlib.util.module_from_spec(spec)
with contextlib.redirect_stdout(io.StringIO()):
    spec.loader.exec_module(known)

MASK = 0xA5
PASSPHRASE = "correct horse battery staple wagon"


def random(first, count):
    """Bytes `first` onwards of `Known` in the test."""
    return bytes(((n * 167 ^ n >> 4) + 61) & 0xFF for n in range(first, first + count))


def subkey(key, nonce):
    """The key that XChaCha20 derives from a key and the first 16 bytes of a nonce."""
    out = ctypes.create_string_buffer(32)
    assert known.sodium.crypto_core_hchacha20(out, nonce[:16], key, None) == 0
    return out.raw


# In the order of `vault_format.md`: vault id 16, vault key 32, recovery key 32, salt 16, three nonces of 24; then the
# file id 16, file key 32, nonce prefix 19, nonce of the wrapped file key 24.
vault_key, recovery_key, salt = random(16, 32), random(48, 32), random(80, 16)
file_key, prefix = random(184, 32), random(216, 19)
KEYS = {
    "CONTROL": random(1000, 32),
    "VAULT_KEY": vault_key,
    "FILE_KEY": file_key,
    "RECOVERY_KEY": recovery_key,
    "PASSPHRASE_KEY": known.argon2id(known.prepare(PASSPHRASE), salt, 65536, 3),
    "RECOVERY_WRAPPING_KEY": known.derive_key(b"sunnycloud vault recovery wrap v1", recovery_key),
    "SEAL_KEY": known.derive_key(b"sunnycloud vault header seal v1", vault_key),
    "FILE_CIPHER_KEY": subkey(file_key, prefix),
    "WRAP_CIPHER_KEY": subkey(vault_key, random(235, 24)),
}
# The entry names (AZ-4659), sealed with a nonce of their own.
KEYS["NAMES_KEY"] = known.derive_key(b"sunnycloud vault names v1", vault_key)
KEYS["NAME_CIPHER_KEY"] = subkey(KEYS["NAMES_KEY"], random(400, 24))
for name, key in KEYS.items():
    print(name, bytes(byte ^ MASK for byte in key).hex())
