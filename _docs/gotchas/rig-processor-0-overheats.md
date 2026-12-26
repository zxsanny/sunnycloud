---
title: rig's processor 0 overheats; timing tests then fail and the server may switch off
applies_when: a heavy command on rig, or a test with a time limit fails there although its code did not change
source: 2026-12-25, loop 43
---

- Processor 0 reached 102 C (its critical limit) under load while processor 1 stayed at 50 C. Look with `sensors | grep Package`.
- `scripts/dev/rig-run.sh` reads the heat, runs the command on the cooler processor and stops before it is critical.
- The kernel also logs corrected memory errors for one module of that processor (`CPU_SrcID#0_Ha#0_Chan#2_DIMM#0`, about 180 in
  one evening): `grep . /sys/devices/system/edac/mc/mc*/ce_count`.
