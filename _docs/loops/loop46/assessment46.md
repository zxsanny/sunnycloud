# Feature assessment — loop 46

loop: 46
feature: zip-dragdrop-mts
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | Open a zip and look into it | covered | `archive.test.ts`, `zip.ui.spec.ts` |
| 2 | Extract all, some, or one file | covered | `extract.test.ts`, `dialogs.test.ts`, `zip.ui.spec.ts` |
| 3 | Zip files and folders from the menu | covered | `archive.test.ts`, `zip.ui.spec.ts`; read by 7-Zip 26 |
| 4 | Add to an existing zip | covered | `archive.test.ts`, `dialogs.test.ts`, `service.made.test.ts` |
| 5 | Zips with a password, both ways | covered | zips of 7-Zip (AES) and Info-ZIP (old encryption) open here; ours opens in 7-Zip |
| 6 | Drag files and folders onto a folder | covered | `FilesPage.drag.test.ts`, `drag.ui.spec.ts` |
| 7 | Drop files from the computer | covered | `FilesPage.drag.test.ts` |
| 8 | Play an MTS video | covered | decoder tests; the shipped ffmpeg 9.1 converts interlaced clips with AC-3 and with LPCM sound |
| 9 | MTS clips that are stored already | covered | migration tried on PostgreSQL 18 with sample rows |
| 10 | A real clip of a camcorder on the live server | open | after the release |
| 11 | Zips on the phone, in a vault; rar, 7z | out-of-scope | not asked |
