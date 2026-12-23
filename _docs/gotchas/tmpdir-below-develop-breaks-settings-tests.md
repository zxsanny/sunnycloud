---
title: With TMPDIR below /develop the tests of sunnycloud-settings and pipeline_data_servers want opposite things
applies_when: when the server suite runs on zxstation and `/tmp` has less than 10 GiB free, or 13 tests of sunnycloud-settings fail together
source: 2026-12-23, loop 23
---

`pipeline_data_servers` needs 10 GiB free in the temporary folder, so a full `/tmp` makes one move `TMPDIR`. A folder below
`/develop/zxsanny` inherits group access, and the settings client refuses a socket folder that others can open: 13 tests of
`sunnycloud-settings` fail. Make the folder private first, and keep its path short (socket paths end at 108 characters):

```bash
mkdir /develop/zxsanny/t23 && setfacl -b -k /develop/zxsanny/t23 && chmod g-s,go-rwx /develop/zxsanny/t23
```

The tests leave folders behind there; remove it afterwards.
