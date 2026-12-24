# The decoder container suite does not run on the rootless Docker of zxstation

- **Seen:** 2026-12-24, `it_10_11` run by hand on `unix:///run/user/1000/docker.sock`.
- **What you see:** the case waits 30 s, then "did not answer hello"; the decoder's log says "inspect decoder socket
  path: Permission denied (os error 13)".
- **Probable cause:** the suite mounts a host folder and passes the host's group id. On a rootless engine the ids inside a
  container are shifted, so the decoder's user may not enter the folder.
- **What to do:** let the `decoder-suite` job of GitHub `ci` run it. Do not open the folder's rights in the harness.
