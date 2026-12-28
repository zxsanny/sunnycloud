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

## Result (2026-12-28): neither is adopted

On rig, `cargo build --locked --workspace --tests` with 8 jobs, through `rig-run.sh` with at most 8 cores; three rounds, the options in
turn inside each round. `mold` 3.1.0 (release file, checksum verified) replaced `lld` on the pinned stable Rust; the `.comment` of a test
program names it. Cranelift is compared with LLVM on the same nightly (2026-12-20), for our own crates only; the libraries stay on LLVM.
The power guard changes the number of cores during a build, so processor time is the figure to compare. Mean of three rounds
(least to most):

| Change in | today (`lld`) | `mold` | nightly, LLVM | nightly, Cranelift |
|---|---:|---:|---:|---:|
| `03_transfer/src/lib.rs` | 28.3 s (27.7–29.2) | 31.9 s (28.9–34.1) | 28.2 s (27.9–28.4) | 27.8 s (27.1–28.3) |
| `contracts/src/lib.rs` | 85.1 s (82.4–86.6) | 99.4 s (94.2–107.8) | 84.3 s (80.9–87.5) | 83.5 s (79.4–85.7) |
| one test file of transfer | 14.8 s (14.7–14.9) | 16.2 s (16.0–16.4) | 15.0 s (14.6–15.3) | 14.4 s (14.1–14.8) |

* `mold`: 10 to 17 % more processor time. The wall times (5 to 48 s for the same build) swing too much to show a gain.
* Cranelift: 1 to 5 % less, inside the spread or close to it, and it needs nightly.
* The code of Cranelift is much slower, and all tests pass with it (two runs each, 8 tests at once; processor time of the second run,
  which compiled nothing):

| Tests | LLVM, wall | Cranelift, wall | LLVM, processor | Cranelift, processor |
|---|---:|---:|---:|---:|
| `vault-core` (28) | 3.4 s, 3.4 s | 59.7 s, 60.8 s | 5.5 s | 97.4 s |
| `sunnycloud-transfer` (332) | 33.5 s, 22.2 s | 101.5 s, 58.7 s | 56.4 s | 360.9 s |

A second look is worth it only when Cranelift is on stable Rust, and then with the cipher crates and `vault-core` left on LLVM.
