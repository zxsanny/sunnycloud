# Spike AZ-4005 (S7): Argon2id unlock time and memory

Status 2026-12-14: **the low-end Android, Mac Safari and iPhone Safari legs are measured; the spike is not finished.**
The iPhone numbers are far slower than its chip explains, so the WASM cap and the final defaults are not decided (AC-3).

## Method

Probe in `AZ-4005_probe/` (`run-on-phone.sh SERIAL`): `argon2 =0.6.0` without `parallel`, Argon2id v0x13, p = 1,
32-byte output, release build for `aarch64-linux-android` (API 30, NDK r28), run with `adb shell`. 20 derivations per
parameter set, one process per set; peak memory is that process's `VmHWM`. Phone: moto g24 (Helio G85, 2 x A75 at
2.0 GHz + 6 x A55 at 1.8 GHz, 3.8 GB RAM, Android 14), the owner's low-end phone (N17); screen awake, 19 to 23 °C.
Each set ran three times over: placed by the system, pinned to the two fast cores, pinned to the six slow cores (one
thread, so one core works).

## moto g24: time in ms (p50 / p95)

| m, t | system places it | fast cores only | slow cores only | peak MiB |
|---|---|---|---|---|
| 64 MiB, 3 (default) | 430 / 445 | 433 / 451 | 735 / 770 | 67 |
| 64 MiB, 4 | 555 / 588 | 563 / 577 | 960 / 1009 | 67 |
| 128 MiB, 3 | 893 / 900 | 884 / 910 | 1453 / 1490 | 131 |
| 128 MiB, 4 | 1157 / 1163 | 1156 / 1177 | 1917 / 1966 | 131 |
| 256 MiB, 3 | 1781 / 1795 | 1782 / 1801 | 2964 / 3024 | 259 |
| 256 MiB, 4 | 2311 / 2342 | 2306 / 2339 | 3890 / 3968 | 259 |

Peak memory is the Argon2 memory plus about 3 MiB (the unit of the tests allows 8).

## For comparison: the development workstation (AMD Ryzen 9 3900XT; not REF-SRV, decides nothing)

p95 ms for t = 3 / t = 4: 64 MiB 133 / 159; 128 MiB 268 / 345; 256 MiB 560 / 698.

## Mac Safari: time in ms (p50 / p95)

Probe in `AZ-4005_probe/web/`: the same derivation as WASM (`src/lib.rs`, release build, single-threaded, no SIMD flag,
no `wasm-opt`, as the web app's build), one module Worker per parameter set, 20 derivations. Safari 27.2, macOS 26.6.2,
MacBook Pro M1 Pro (`ssh zxmac`). The Mac was in use: load average 9 to 11 with about 80 % of the processors idle.

| m, t | p50 / p95 | max | WASM memory MiB |
|---|---|---|---|
| 64 MiB, 3 (default) | 108 / 121 | 159 | 65 |
| 64 MiB, 4 | 146 / 158 | 163 | 65 |
| 128 MiB, 3 | 224 / 235 | 265 | 129 |
| 128 MiB, 4 | 303 / 320 | 343 | 129 |
| 256 MiB, 3 | 476 / 506 | 529 | 257 |
| 256 MiB, 4 | 646 / 666 | 674 | 257 |

Every set is inside the 2 s browser budget. 512 MiB was not measured (not in the spike's sets).

To run it: build with `cargo build --release --lib --target wasm32-unknown-unknown` from `src/`, put `argon_probe.wasm`
beside the files of `web/`, start `serve.py` there and open `http://HOST:8765/?dev=NAME`; lines land in `results.txt`.

## iPhone Safari: time in ms (p50 / p95), not yet usable for the cap

2026-12-14, iPhone 13 Pro (A15), Safari 27.2, same probe and page as the Mac, screen on, on charge.

| m, t | p50 / p95 | max | WASM memory MiB |
|---|---|---|---|
| 64 MiB, 3 (default) | 4095 / 4313 | 4340 | 65 |
| 64 MiB, 4 | 6052 / 6236 | 6309 | 65 |
| 128 MiB, 3 | 9331 / 9524 | 9698 | 129 |
| 128 MiB, 4 | 12659 / 12834 | 13358 | 129 |
| 256 MiB, 3 | 19251 / 19704 | 19767 | 257 |
| 256 MiB, 4 | 26175 / 26699 | 26882 | 257 |

About 40 times the Mac, and the first run is as slow as the twentieth (an earlier run of the first two sets gave the
same: 3910 and 5732). Lockdown Mode was on for the first run. A second run with it off (Chrome on iOS 27.3, same phone) gave the same 4.0 s
and 5.8 s at 64 MiB. A plain JavaScript loop of 200 million steps took 8.7 s on the phone and 0.44 s in Mac Safari, and
a small Argon2 run 350 ms against 9 ms. So the phone runs all code about 20 to 40 times slower than its chip should;
the cause is not found (Low Power Mode and thermal state were not checked). The leg is inconclusive and is not
chased further for now.
Memory was no problem up to 257 MiB. Until the cause is known these numbers decide nothing.

## What the phone numbers allow (AC-14: unlock at most 1 s native)

- **Default 64 MiB, t = 3, p = 1 holds**, also on the slow cores alone (0.77 s).
- **Mobile memory cap: 128 MiB is proposed.** At t = 3 it unlocks in 0.91 s where the system put the work (the fast
  cores), but in 1.49 s if held to the slow cores, for example by a power saver (not measured inside the app). 64 MiB
  would hold in every placement, and then a vault created with more memory would not open on a phone. 256 MiB misses
  the budget everywhere.

## Decided (owner decision D48, 2026-12-15)

| Value | Decision | Reason |
|---|---|---|
| Default for new vaults | 64 MiB, t = 3, p = 1 | holds everywhere measured, 0.77 s also on the slow cores of the moto g24 |
| Cap in the browser (WASM) | 128 MiB | 0.24 s in Mac Safari; a hostile header costs at most about 131 MiB of the 250 MB of AC-14 |
| Cap on phones | 128 MiB | 0.91 s on the moto g24 |
| Cap for creating or rewrapping a vault, every platform | 128 MiB | every client can then open every vault |
| Cap for opening on a computer (native) | 512 MiB | as before (AC-61) |

Not proven, and accepted with the decision: iPhone Safari (the run above is inconclusive), Chrome on Android, the native
code on an iPhone, and 1.49 s instead of 1 s for a 128 MiB vault on a weak phone held to its slow cores. They are
measured again before v1.2 ships. Card: `_docs/02_task_plans/az-4005-vault-memory-limits/decisions.md`.
