# Loop 15 smoke: the server limit slider (AZ-4738)

Branch: loop/15-quota-limit-slider. Run on 2026-12-22 against a stack of its own (`ACC_NAME=sunnycloud-acc15`,
`ACC_PORT_BASE=19100`, `ACC_DEFAULT_QUOTA=` empty), release build of this branch, Chromium. Script: `smoke15.mjs`.

## Agent walk: 6/6 PASS

- [x] The server answers the size of its disk (equal to `df`)
- [x] The slider starts at "No limit" and there is nothing to save
- [x] A drag alone stores nothing
- [x] The saved limit holds (free space follows it) and is there after a reload
- [x] The right end removes the limit
- [x] Signed out: 401; no page error

Also in Chromium with a fake server at 1632, 1280 (light) and 390 px: drag, arrow key, save, End, save.
Seen, not from this change: at 390 px the admin tab bar is wider than the page (every admin tab).

## For the operator

Nothing.
