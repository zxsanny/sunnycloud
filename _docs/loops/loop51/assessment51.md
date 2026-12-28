# Feature assessment — loop 51

loop: 51
feature: rust-duplicate-libraries
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | A table of all duplicates with who holds them back | covered | the item, 32 names |
| 2 | The removable ones are gone | covered | `zbus` 6; two pairs that need an older version of our own library stay, with the reason |
| 3 | A build from nothing before and after | covered | 2,907 and 2,886 s of processor time |
| 4 | Full tests, `cargo deny`, `cargo audit` | covered | the loop's checks |
| 5 | The settings window's driver on `zbus` 5 | partly covered | connected and listed on a real accessibility bus; the window test needs a display and was not run |
