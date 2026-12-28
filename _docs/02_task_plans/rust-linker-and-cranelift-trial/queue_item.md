---
kind: queue-item
order: 560
source: operator in chat, 2026-12-28 (build and test time of the Rust code)
origin: operator
depends_on: [rust-shared-build-cache]
status: claimed
loop: 50
branch: dev
blocked_on: 
created: 2026-12-28
scanned:
---
# Trial: a faster linker and code generator for development builds

## Problem
After a change most of the wait is compiling our own crates and linking the test programs. Two known options were not
measured here: the `mold` linker and the Cranelift code generator. Expected gain: small for `mold`, since Rust 1.97 on
x86-64 Linux already links with `lld` (loop 20 dropped an explicit `lld` setting as a no-op); unknown for Cranelift.

## Outcome
Both are measured on this project, and each is adopted or refused with its numbers.

## Code sections
`src/.cargo/config.toml`, `src/Cargo.toml` (`[profile.dev]`), `src/rust-toolchain.toml`.

## Acceptance checks
1. For each option against today's settings, on the same cores and at least three rounds: a rebuild after a change in one
   component, in `src/contracts` and in one test file; for Cranelift also the running time of the `vault-core` and
   transfer tests, since its code is slower.
2. An option is adopted only when the gain is larger than the spread of the runs and all tests pass with it.
3. The result is written in `_docs/02_document/deployment/environment_strategy.md`, a refusal included.

## Needs
`mold` as a release binary in a user folder. Cranelift needs a nightly toolchain, used for the trial only.

## Constraints
The project stays on the pinned stable Rust, so Cranelift is not adopted while it needs nightly. Release builds do not
change. Measure after the test programs were merged into one per component, because the merge changes the share of linking.
