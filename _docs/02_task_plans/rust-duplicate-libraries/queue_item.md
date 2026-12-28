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
