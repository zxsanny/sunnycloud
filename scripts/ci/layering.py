#!/usr/bin/env python3
"""Dependency layering rules, checked as cargo-deny bans (ADR-009, ADR-015; AZ-4466).

Every rule looks at normal and build edges only (`--exclude-dev`): a dev-dependency never ships.

  * The workspace rule looks at the whole graph. `wrappers` is the full list of crates allowed to depend
    directly on the banned one; a name in no list may not.
  * A crate rule looks at the tree of one package, with the features and target given, and bans crates
    anywhere in it.

Which features a release build turns on is not checked here: cargo's metadata unifies the features of the
dev-dependencies, so the test-only features always look enabled (`check-release-symbols.sh` checks the images). For the
same reason a crate that only one feature brings in is looked for with `cargo tree` (`absent`), which resolves the features
of the one package.

Usage: layering.py WORKSPACE_DIR. Exit 0 all rules hold, 1 a rule is broken. Needs cargo-deny.
"""

import json
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

COMPONENTS = {
    "sunnycloud-identity": "components/01_identity",
    "sunnycloud-tree": "components/02_tree",
    "sunnycloud-transfer": "components/03_transfer",
    "sunnycloud-blobstore": "components/04_blobstore",
    "sunnycloud-sync-feed": "components/05_sync_feed",
    "sunnycloud-sharing": "components/06_sharing",
    "sunnycloud-admin": "components/07_admin",
    "sunnycloud-quota": "components/07a_quota",
    "media-api": "components/08_media_jobs",
    "sunnycloud-http-api": "components/11_http_api",
    "sunnycloud-vault-service": "components/20_vault_service",
    "sunnycloud-data-server": "components/21_data_server",
    "sunnycloud-live-edit": "components/22_live_edit",
    "sunnycloud-testkit": "components/testkit",
}
SERVER_CRATES = ["contracts", "sunnycloud-server", *COMPONENTS]

# A wrapper that matches no crate: nothing may depend on the banned one.
NOBODY = ["no-crate-may"]

SQLX_USERS = [
    "media-api", "sc_audit", "sc_db", "sc_testdb", "sunnycloud-blobstore", "sunnycloud-data-server",
    "sunnycloud-identity", "sunnycloud-live-edit", "sunnycloud-quota", "sunnycloud-sharing", "sunnycloud-sync-feed",
    "sunnycloud-testkit", "sunnycloud-transfer", "sunnycloud-tree", "sunnycloud-vault-service",
]
SC_DB_USERS = [
    "contracts", "media-api", "sc_audit", "sc_observability", "sc_testdb", "sunnycloud-admin",
    "sunnycloud-blobstore", "sunnycloud-data-server", "sunnycloud-identity", "sunnycloud-live-edit", "sunnycloud-quota", "sunnycloud-server",
    "sunnycloud-sharing", "sunnycloud-sync-feed", "sunnycloud-testkit", "sunnycloud-transfer",
    "sunnycloud-tree", "sunnycloud-vault-service",
]
CONTRACTS_USERS = [
    "media-api", "sunnycloud-admin", "sunnycloud-blobstore", "sunnycloud-data-server",
    "sunnycloud-http-api", "sunnycloud-identity", "sunnycloud-live-edit", "sunnycloud-quota", "sunnycloud-server",
    "sunnycloud-sharing", "sunnycloud-sync-feed", "sunnycloud-testkit", "sunnycloud-transfer",
    "sunnycloud-tree", "sunnycloud-vault-service",
]
RATELIMIT_USERS = ["sc_observability", "sunnycloud-identity", "sunnycloud-server", "sunnycloud-sharing"]
# `contracts` holds no HTTP type: the web framework is for the delivery layer, the ops listener and the worker.
AXUM_USERS = ["sc_observability", "sunnycloud-http-api", "sunnycloud-worker"]
# The native client is for the client crates only; `contracts` and the server never pull it in.
SYNC_CORE_USERS = ["mobile_backup", "mobile_vault", "sunnycloud-daemon"]

WASM = "wasm32-unknown-unknown"
HOST = "x86_64-unknown-linux-gnu"

NETWORK = [
    "tokio", "mio", "async-std", "smol", "reqwest", "hyper", "h2", "ureq", "curl", "socket2",
    "rustls", "native-tls", "openssl",
]
FILE_IO = ["tempfile", "fs-err", "memmap2", "rusqlite", "sqlx", "notify"]
UNIFFI = [
    "uniffi", "uniffi_bindgen", "uniffi_core", "uniffi_internal_macros", "uniffi_macros",
    "uniffi_meta", "uniffi_pipeline",
]
MEDIA_LIBRARIES = [
    "ffmpeg-next", "ffmpeg-sys-next", "libvips", "libvips-rs", "libheif-rs", "libheif-sys", "image",
]


def off_pin(name, version):
    """Every version of `name` but `version`."""
    return [f"{name}:<{version}", f"{name}:>{version}"]


VAULT_PINS = [
    *off_pin("chacha20poly1305", "0.11.0"), *off_pin("poly1305", "0.9.1"), *off_pin("aead-stream", "0.6.0"),
    *off_pin("argon2", "0.6.0"), *off_pin("blake2", "0.11.0"), *off_pin("blake3", "1.8.7"),
    *off_pin("icu_normalizer", "2.4.0"), *off_pin("icu_normalizer_data", "2.4.0"),
]


@dataclass
class Rule:
    name: str
    package_dir: str = ""
    deny: list = field(default_factory=list)
    wrapped: dict = field(default_factory=dict)
    features_denied: dict = field(default_factory=dict)
    features: str = ""
    no_default_features: bool = False
    target: str = ""
    absent: list = field(default_factory=list)


def workspace_rule():
    wrapped = {name: ["sunnycloud-server"] for name in COMPONENTS}
    wrapped.update(
        {
            # The composition root, the test harnesses and the stub are never shipped inside another crate.
            "sunnycloud-server": NOBODY,
            "sc_testdb": NOBODY,
            "sunnycloud-testkit": NOBODY,
            "sunnycloud-settings-testkit": NOBODY,
            # Clients cannot depend on server-only crates; 11 holds no SQL and builds no limiter.
            "contracts": CONTRACTS_USERS,
            "sc_db": SC_DB_USERS,
            "sqlx": SQLX_USERS,
            "sc_ratelimit": RATELIMIT_USERS,
            "axum": AXUM_USERS,
            "sync-core": SYNC_CORE_USERS,
            # One implementation of the D17 sealing suite: 04 seals and opens every data server bundle (D19).
            "hpke": ["sunnycloud-blobstore"],
        }
    )
    return Rule(
        name="workspace: ADR-015 component edges, test crates, SQL and server-only crates",
        wrapped=wrapped,
        deny=off_pin("uniffi", "0.32.2"),
    )


def crate_rules():
    server_only = [*SERVER_CRATES, "sc_db", "sc_testdb"]
    rules = [
        Rule(
            "sunnycloud-server default build: no vault crate, no test crate",
            "server",
            deny=["sunnycloud-vault-service", "vault-core", "sc_testdb", "sunnycloud-testkit", "rcgen"],
        ),
        Rule(
            "media-shared (ADR-009) is a types crate",
            "media-shared",
            deny=[
                *server_only, "sqlx", "reqwest", "hyper", "hyper-util", "axum", "h2", "mio",
                "socket2", "rustls", "tokio",
            ],
        ),
        Rule(
            "sunnycloud-worker: no database, server or media library",
            "worker",
            deny=[*server_only, "sqlx", "sc_audit", *MEDIA_LIBRARIES],
        ),
        Rule("decoder-runner: no SQL", "decoder", deny=["sqlx", "sc_db"]),
        # What reads an office file a person uploaded runs only in the Office process (ADR-009).
        Rule(
            "sunnycloud-server reads no office file",
            "server",
            deny=["betteroffice-opc", "betteroffice-xlsx", "office-runner", "sunnycloud-excel"],
        ),
        Rule("office-runner: no database, no server", "office", deny=[*server_only, "sqlx"]),
        Rule(
            "sc_observability reaches no contracts",
            "shared/observability",
            deny=["contracts"],
        ),
        Rule(
            "mobile_backup: sync-core and helpers only",
            "mobile_backup",
            deny=[*server_only, "vault-core"],
        ),
        Rule(
            "mobile_backup with uniffi: sync-core and helpers only",
            "mobile_backup",
            deny=[*server_only, "vault-core"],
            features="uniffi",
        ),
        Rule(
            "mobile_vault with uniffi: the app's library from v1.2 on, no server crate",
            "mobile_vault",
            deny=server_only,
            features="uniffi",
        ),
    ]
    protocol_never = [
        *server_only, "reqwest", "mio", "hyper", "sync-core", "sync-core-wasm", "media-shared",
        "sunnycloud-worker", "sqlx", "tokio", "sc_clock", *UNIFFI,
    ]
    for target in (HOST, WASM):
        # On wasm32 `getrandom` of sc_ids brings wasm-bindgen; natively nothing may.
        never = [*protocol_never, "wasm-bindgen"] if target == HOST else protocol_never
        rules.append(Rule(f"sync-core-proto ({target})", "sync-core-proto", deny=never, target=target))
        rules.append(
            Rule(
                f"sync-core-wasm ({target}): no native client, no uniffi",
                "sync-core-wasm",
                deny=["tokio", "reqwest", "mio", "sync-core", *server_only, *UNIFFI],
                target=target,
            )
        )
    rules += [
        Rule(
            "sync-core without uniffi: no uniffi, no wasm-bindgen, no test CA",
            "sync-core",
            deny=[*server_only, *UNIFFI, "wasm-bindgen", "rcgen"],
            target=HOST,
        ),
        Rule(
            "sunnycloud-daemon: no uniffi, no server crate",
            "desktop/daemon",
            deny=[*server_only, *UNIFFI],
            target=HOST,
        ),
    ]
    vault_local = [*server_only, "sc_ids", "sc_clock", "sc_config", "sc_error", "sync-core", "sync-core-proto"]
    # The no_std claim of the core build: no linked dependency compiles its std code.
    no_std = {
        name: ["std"]
        for name in ("aead", "aead-stream", "argon2", "base64", "blake3", "chacha20", "chacha20poly1305", "zeroize")
    }
    rules += [
        *(
            Rule(
                f"vault-core core build ({target}): pure, no system randomness, no std, exact pins",
                "vault-core",
                deny=[*vault_local, *NETWORK, *FILE_IO, "rayon", *VAULT_PINS],
                absent=["getrandom"],
                features_denied=no_std,
                no_default_features=True,
                target=target,
            )
            for target in (HOST, WASM)
        ),
        Rule(
            "vault-core with policy and OS randomness: pure, exact pins",
            "vault-core",
            deny=[*vault_local, *NETWORK, *FILE_IO, "rayon", *VAULT_PINS],
            features="passphrase-policy,os-rng",
            no_default_features=True,
            target=HOST,
        ),
        Rule(
            "vault-core wasm: pure, no getrandom",
            "vault-core",
            deny=[*vault_local, *NETWORK, *FILE_IO, *VAULT_PINS],
            absent=["getrandom"],
            features="wasm,passphrase-policy",
            no_default_features=True,
            target=WASM,
        ),
        Rule(
            "vault-core with uniffi: no sunnycloud or network crate",
            "vault-core",
            deny=[*vault_local, *NETWORK, *VAULT_PINS],
            features="uniffi,os-rng,passphrase-policy",
            no_default_features=True,
            target=HOST,
        ),
    ]
    return rules


def toml_for(rule):
    """The rule as a cargo-deny configuration; a JSON string or array is also a TOML one."""
    entries = [f"    {{ crate = {json.dumps(spec)} }}," for spec in rule.deny]
    entries += [
        f"    {{ crate = {json.dumps(spec)}, wrappers = {json.dumps(users)} }},"
        for spec, users in rule.wrapped.items()
    ]
    lines = ["[bans]", 'multiple-versions = "allow"', "deny = [", *entries, "]"]
    for crate, features in rule.features_denied.items():
        lines += ["", "[[bans.features]]", f"crate = {json.dumps(crate)}", f"deny = {json.dumps(features)}"]
    return "\n".join(lines) + "\n"


def selection(rule, workspace):
    """The package, features and target of the rule, as cargo-deny and cargo take them."""
    line = ["--manifest-path", str(workspace / rule.package_dir / "Cargo.toml"), "--locked"]
    if rule.no_default_features:
        line.append("--no-default-features")
    if rule.features:
        line += ["--features", rule.features]
    if rule.target:
        line += ["--target", rule.target]
    return line


def bans_hold(rule, workspace, config):
    line = ["cargo", "deny", *selection(rule, workspace), "--config", str(config), "--exclude-dev"]
    # A wrapper list names who may depend on a crate; one that does not today is not a fault.
    line += ["--log-level", "error", "check", "--allow", "unused-wrapper", "bans"]
    return subprocess.run(line, check=False).returncode == 0


def absent_ones_are_absent(rule, workspace):
    if not rule.absent:
        return True
    line = ["cargo", "tree", *selection(rule, workspace), "--edges", "normal,build", "--prefix", "none"]
    listed = subprocess.run(line, check=True, stdout=subprocess.PIPE, text=True).stdout
    linked = {package.split()[0] for package in listed.splitlines() if package}
    found = sorted(linked.intersection(rule.absent))
    for crate in found:
        print(f"[layering] {crate} is linked", file=sys.stderr)
    return not found


def main(arguments):
    if len(arguments) != 1:
        print("usage: layering.py WORKSPACE_DIR", file=sys.stderr)
        return 2
    workspace = Path(arguments[0]).resolve()
    rules = [workspace_rule(), *crate_rules()]
    broken = []
    with tempfile.TemporaryDirectory() as scratch:
        for number, rule in enumerate(rules):
            config = Path(scratch) / f"rule-{number}.toml"
            config.write_text(toml_for(rule))
            print(f"[layering] {number + 1}/{len(rules)} {rule.name}", flush=True)
            if not (bans_hold(rule, workspace, config) and absent_ones_are_absent(rule, workspace)):
                broken.append(rule.name)
    if broken:
        print("[layering] FAILED:\n  " + "\n  ".join(broken), file=sys.stderr)
        return 1
    print(f"[layering] OK: {len(rules)} rules hold")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
