# Implementation report — loop 31 (AZ-4778, AZ-4779)

**AZ-4778**: the vault's list stays on the screen while new names are opened, and the panel shows all files being added as one row.
**AZ-4779**: a vault name has up to 256 characters. New names are sealed as version 2 (1,444 characters); version 1 is read for good.

## Review (independent, Opus)

| # | severity | finding | result |
|---|----------|---------|--------|
| 1 | High | A cut name could become `..` in a zip | fixed, tested |
| 2 | Medium | `admin restore --path` refused long vault names | fixed (`split_stored_path`), tested |
| 3 | Medium | The panel could name the failed file as added | fixed, tested |
| 4 | Low | The phone gives the system the whole name when it saves | AC-6 limited to the web app; not tried on a device |
| 5 | Low | A start with `base_revision` had its ignored name checked | fixed |
| 6 | Low | Four documents and one message with the old limit | fixed |

## Discovered during implementation
- A test of 20 created a folder under a long name in a folder that was not a vault yet: it uses the version 1 form now.
- The Kotlin vector test read a text with a recursive pattern, which the longer names overflow: fixed.

## CI-parity: PASS
`rust-lint.sh`, `check-migrations.sh`, the five quick checks, `check-coverage.sh` (4,888 of 4,890, the other two green on a re-run: one test corrected, one timed out under load), the server legs `vault` and `test-clock`, `test_hold`, `vault-core-ci.sh` native, wasm, licences, uniffi, `mobile-check-bindings.sh`, web typecheck, lint, unit and browser tests, `flutter analyze` and `flutter test`. Not run: the Swift leg (needs macOS), the Android app build.
