# Feature assessment — loop 36

loop: 36
feature: upload-links
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-24
**Implement pass**: `_docs/03_implementation/batch_AZ-4787-4789_loop36_report.md`
**Verdict**: COMPLETE — 11 covered / 4 out-of-scope / 0 gap-clear / 0 gap-unclear

Tests: S = `06_sharing/tests/sharing/upload_links.rs`, T = `03_transfer/tests/transfer/link_*.rs`, H = `11_http_api/tests/it/sharing/link_uploads.rs`,
C = web component tests, B = browser test `src/web/tests/e2e/upload-link.spec.ts`, W = smoke walk.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S1 | The owner makes a link of a folder with an expiry, a password and a total size | covered | S, C, B, W |
| S2 | A visitor sends small and large files without an account | covered | T, H, C, B, W |
| S3 | A visitor learns and changes nothing else | covered | T, H, W |
| S4 | The limits hold when many send at once | covered | T |
| S5 | Revoked or expired, also during an upload | covered | S, T, C, B, W |
| S6 | Go on after a lost connection, or in a later visit | covered | T, C, W |
| S7 | A lost answer saves nothing twice | covered | T, C |
| S8 | The owner sees what a link took in, and in the history where a file came from | covered | H, C, W |
| D1 | The password's grant runs out during a long upload | covered | C |
| D2 | A phone browser, the keyboard alone | covered | W |
| D3 | The token in the logs of the proxies | covered | masked in Caddy and nginx, tried with both |
| D4 | Folders from a visitor | out-of-scope | the page says so |
| D5 | Making upload links in the phone and desktop apps | out-of-scope | spec |
| D6 | A virus check | out-of-scope | owner, D80: a warning instead |
| D7 | An email to the owner when files arrive | out-of-scope | not asked for |
