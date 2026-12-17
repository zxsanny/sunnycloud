---
title: The shell of an Android phone calculates with 32-bit numbers; addresses of a 64-bit process come out wrong without an error
applies_when: a script on the phone does arithmetic on addresses or sizes above 2 GiB, for example to copy the memory of an app from /proc/<pid>/mem
source: 2026-12-17, AZ-4027: a memory search found no key in an open vault, where one must be
---

`$((0x7b12345000 / 4096))` in `adb shell` (mksh) is cut to 32 bits. `dd` then reads other places or nothing, and the copy looks
complete: here it was 453 MiB, always the same size, with only the low addresses in it. The right one was 887 MiB.

Read `/proc/<pid>/maps` through `adb shell cat`, calculate on the host, and send the phone `dd` lines with finished numbers.

A search that finds nothing proves something only when the same search finds the thing where it must be: search the memory of the
open vault first, then the locked one.
