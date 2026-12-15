---
title: Run acceptance-down.sh before acceptance-up.sh when the last run is old
applies_when: starting the acceptance stack while /develop/zxsanny/sunnycloud-acceptance already exists
source: loop 1 (text editor), 2026-12-14, AZ-4635
---

The database of the acceptance stack lives on tmpfs, its blobs do not. A new database beside old blobs makes the API
restart forever with `epoch marker: database epoch 0 is below the .epoch marker`, and `acceptance-up.sh` ends with "api
ops did not answer 200". `scripts/dev/acceptance-down.sh` removes the old data; then start again.
