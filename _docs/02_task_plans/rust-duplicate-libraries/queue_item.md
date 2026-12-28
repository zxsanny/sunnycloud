---
kind: queue-item
order: 570
source: operator in chat, 2026-12-28 (build and test time of the Rust code)
origin: operator
depends_on: []
status: claimed
loop: 51
branch: dev
blocked_on: 
created: 2026-12-28
scanned:
---
# Fewer libraries built in two versions

## Problem
`cargo tree -d` lists 66 library names more than once: 34 of them in two or more versions, the others in one version
compiled with different features. Each is compiled again and enlarges the disk use. Most pairs come from libraries of
others and cannot be changed here, so the expected gain is small. Examples (2026-12-28):

| Library | Older version is pulled in by |
|---|---|
| yrs 0.27 | betteroffice-xlsx 0.7.1 |
| sha2 0.10, rand 0.8 | oauth2 5.0.0, openidconnect 4.1.0 (sha2 also betteroffice-xlsx) |
| zbus 5 | accesskit, ksni 0.3.8, secret-service 5.2.0 |
| tiny-skia 0.11, rustix 0.38 | sctk-adwaita, winit 0.30 and calloop (the desktop window) |
| hashlink 0.11 | sqlx-core 0.9.1 (the newer one: rusqlite 0.41) |

## Outcome
Every duplicate that a change of our own manifests can remove is removed; the rest are listed with the library that holds
them back.

## Code sections
`src/Cargo.toml` (`[workspace.dependencies]`), the crates' `Cargo.toml`, `src/Cargo.lock`, `src/deny.toml`.

## Acceptance checks
1. A table of all duplicates: versions, who pulls in each, removable now or waiting for whom.
2. The removable ones are gone from `cargo tree -d`.
3. A build from nothing before and after: CPU time and disk.
4. The full test suite, `cargo deny` and `cargo audit` pass.

## Needs
none

## Constraints
No library is forked or patched for this, and no security library is moved to an older version. Behaviour does not change.

## Result (2026-12-28): one pair removed, 32 wait for others

`zbus` 6 and what it brought (`zbus_macros` 6, `zbus_utils`, `zruntime` and others) came only from the test tool that drives the settings
window. It now uses `zbus` 5 like Slint, the keyring and the app. No accepted advisory is added: those of `zbus` 5 are in the build
through these parents already. The changed calls were run against a real accessibility bus; the window test itself needs a display (Xvfb)
that rig does not have, and was not run.

`cargo tree -d` for Linux, 34 names in two or more versions before, 32 after:

| Held back by | Older versions it needs |
|---|---|
| `openidconnect` 4.1.0 and `oauth2` 5.0.0 (the newest releases) | sha2 0.10, digest 0.10, block-buffer 0.10, crypto-common 0.1, const-oid 0.9, cpufeatures 0.2, hmac 0.12, rand 0.8, rand_chacha 0.3, rand_core 0.6, getrandom 0.2, der 0.7, pkcs8 0.10, spki 0.7, pem-rfc7468 0.7, signature 2, thiserror 1, itertools 0.14, base64 0.22 |
| `axum` 0.8.9 and `tokio-tungstenite` 0.29 (WebSocket) | rand 0.9, rand_chacha 0.9, rand_core 0.9, getrandom 0.3, base64 0.22; digest 0.10 and its group through sha1 0.10 |
| `slint` 1.18.1 (the settings window: winit 0.30, sctk-adwaita and others) | rustix 0.38, linux-raw-sys 0.4, tiny-skia and tiny-skia-path 0.11, smol_str 0.2, hashbrown 0.14 to 0.16, foldhash 0.1, itertools 0.12, thiserror 1, miniz_oxide 0.8 |
| `betteroffice-xlsx` 0.7.1 (0.8.0 needs the same) | yrs 0.27, sha2 0.10; constant_time_eq 0.6 through zip |
| `sqlx` 0.9.1 (the newest) | hashlink 0.11, base64 0.22 |
| others | syn 2 (many derive macros), constant_time_eq 0.4 (`blake3`), rustix 0.38 (`prometheus`), thiserror 1 (`maxminddb-writer`), itertools 0.12 (`prometheus-parse`) |

Two pairs could go only by moving our own library **back**, and stay: `yrs` 0.28 to 0.27 (the shared text of live editing) and `rusqlite`
0.41 to one with `hashlink` 0.11 (an older bundled SQLite). One compiled library less is not worth an older version there.

Another 32 names appear in one version compiled twice: for the program and for build tools, or with other features. Our manifests do not
decide that.

A build from nothing (`cargo build --locked --workspace --tests`, 8 jobs each, both builds side by side on rig, once):

| | Before | After |
|---|---:|---:|
| Processor time | 2,907 s | 2,886 s |
| Packages compiled | 667 | 663 |
| Disk | 11,215 MB | 11,159 MB |

Less than 1 %, as expected: no reason to look for more here until `openidconnect` or Slint move.
