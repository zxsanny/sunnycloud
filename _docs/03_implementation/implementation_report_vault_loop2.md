# Implementation Report: the vault (loop 2)

**Date**: 2026-12-17 | **Branch**: `loop/2-vault` | **Batches**: 234 to 241, 14 tasks | **For**: v1.2

A person can keep some files in a vault: the files and their names are encrypted on their device, and the server never has the key.
It works in the web app and in the Android app, with one passphrase and one recovery key for both. Ordinary folders are unchanged, and
v1.0 and v1.1 have nothing of it.

**Decided by the owner**: a device remembers the vault it knows (D53), names are encrypted (D54), the screens of web and phone
(2026-12-17).

**Before v1.2 can be released**: an outside firm reviews the encryption (`_docs/OPERATOR_TODO.md` N20). What to send them is
`_docs/02_document/components/19_vault_core/review_package.md`.

**Details**: `implementation_completeness_loop2_report.md` (what is open and why), the batch reports 234 to 241, the cumulative reviews
234-236, 237-239 and 240-241.
