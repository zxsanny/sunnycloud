---
kind: queue-item
order: 580
source: operator in chat, 2026-12-28 (comparison of Rust, Blood and Rattle on the Office save check)
origin: operator
depends_on: []
status: blocked
blocked_on: a session on zxstation, N28, or the owner's yes to a guarded release build on rig (rig_runbook.md allows one for the images of a release only)
created: 2026-12-28
scanned:
---
# Faster unzipping in the Office save check

## Problem
Before a save of an Office file is accepted, the check unpacks the original and the saved file. Unpacking is about half
of its time. Measured on rig, one core, release build, three comparisons of an 11 MB workbook with itself (six files
unpacked, 283 MB in all):

| Unzip library | Unpacking | Whole check |
|---|---|---|
| `zlib-rs` 0.6.9 (the product uses it, through `zip` and `flate2`) | 0.61-0.64 s | 1.2-1.3 s |
| `miniz_oxide` 0.9.1 | 0.78-0.82 s | 1.3-1.4 s |
| the `inflate` example of the Rattle language | 0.24 s | 0.63 s (its XML reader differs too) |

The unpacking rows were taken with our own small zip reader around each library, not with the product's `zip`. A library
as fast as the last row would save about 0.12 s for each save of an 11 MB workbook, and less for smaller files.

## Outcome
The check unpacks with a faster library, or the present one stays and the numbers say why.

## Code sections
`src/excel/src/check.rs` (`lost`, through `ooxml_opc::unzip_parts_with_limits`), `src/office/src/check.rs`. The unzipping
itself is inside `betteroffice-opc` 0.7.1, a library of others, so its choice is made by a `flate2` feature or by
unpacking in our own code.

## Acceptance checks
1. Candidates (at least `libdeflater` and `flate2` with `zlib-ng`) are timed against today's build on the same core, at
   least five rounds, with a large workbook and a typical small one; peak memory is recorded too.
2. A candidate is adopted only when the whole check gets at least 20 % faster on the large workbook.
3. The answers stay the same: the existing tests pass, and damaged, cut and oversized zips get the same verdict as before.
4. The limit on unpacked size (`MOST_UNPACKED`) and the refusal of unsafe names still hold, each with a test.
5. The numbers and the decision are written in this item, a refusal included.

## Constraints
`check.rs` is also compiled for the browser (`src/excel/src/room.rs`), where a C library is not wanted: that build keeps
the present library, and its size does not grow. The files come from people and are not trusted, so a library written in C
needs a stated reason and stays inside the separate check process. No second zip reader where the present one can be
given the faster library.

## Notes for the one who takes it (2026-12-28)
Not measured yet. A candidate needs no second zip reader in one case only: `flate2` with `zlib-ng` is a feature of the library that
`betteroffice-opc` already uses, but Cargo turns it on for the whole server program, not for the check process alone. With
`libdeflater` the check must unpack in its own code (`zip` gives the packed bytes of an entry through `by_index_raw`).
