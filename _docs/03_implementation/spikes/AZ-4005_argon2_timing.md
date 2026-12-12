# Spike AZ-4005 (S7): Argon2id unlock time and memory

Status 2026-12-12: **the low-end Android leg is measured; the spike is not finished.** iPhone Safari and Mac Safari are
`NOT-RUN(H-IOS)` (operator needs N15, N16), so the WASM cap and the final defaults are not decided (AC-3).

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

## What the phone numbers allow (AC-14: unlock at most 1 s native)

- **Default 64 MiB, t = 3, p = 1 holds**, also on the slow cores alone (0.77 s).
- **Mobile memory cap: 128 MiB is proposed.** At t = 3 it unlocks in 0.91 s where the system put the work (the fast
  cores), but in 1.49 s if held to the slow cores, for example by a power saver (not measured inside the app). 64 MiB
  would hold in every placement, and then a vault created with more memory would not open on a phone. 256 MiB misses
  the budget everywhere.
- To be decided with the Safari legs: the defaults, the WASM cap and this mobile cap (AC-2). The iPhone leg has to
  confirm that 128 MiB also holds on iOS.
