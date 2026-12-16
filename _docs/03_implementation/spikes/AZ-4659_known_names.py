#!/usr/bin/env python3
"""Two encrypted names made from `vault_format.md` alone, without any code of `vault-core`: the constants of
`known_names` in `src/vault-core/src/name/tests.rs`. AZ-4015 replaces this with the full vector file.
"""
import base64
import contextlib
import importlib.util
import io
import pathlib

spec = importlib.util.spec_from_file_location("known", pathlib.Path(__file__).with_name("AZ-4010_known_vault.py"))
known = importlib.util.module_from_spec(spec)
with contextlib.redirect_stdout(io.StringIO()):
    spec.loader.exec_module(known)


def seal_name(vault_key, vault_id, label, file_id, name, nonce):
    content = file_id + bytes([len(name.encode())]) + name.encode().ljust(104, b"\0")
    assert len(content) == 121
    key = known.derive_key(b"sunnycloud vault names v1", vault_key)
    return base64.urlsafe_b64encode(b"\x01" + known.seal(key, nonce, label + vault_id, content)).decode()


vault_id, vault_key = bytes(range(16)), bytes(range(16, 48))
file_id, nonce = bytes(range(0xD0, 0xE0)), bytes(range(0x40, 0x58))
for constant, label, entry_id, name in (
    ("FILE", b"file name", file_id, "Звіт 2026.pdf"),
    ("FOLDER", b"folder name", bytes(16), "Папери"),
):
    text = seal_name(vault_key, vault_id, label, entry_id, name, nonce)
    assert len(text) == 216
    print(constant, text)
