# Code Review Report

**Batch**: cumulative 201-203 (AZ-3884 last check, AZ-3909 package note, AZ-3910 release checks) | **Date**: 2026-12-12 | **Verdict**: PASS

Scope: `c70e27c^..7dcc8c9`. Batches 201 and 202 changed docs only; the code is batch 203 (two CI scripts, the workflow,
one doc comment).

| Phase | Result |
|-------|--------|
| 1 Spec | Every AC maps to evidence in its batch report. The parts left out (screen runs of IT-15-3 and FT-P-50, the IPC capture, the sentinel log run) are named with the reason: integration-layer tests, owner's direction of 2026-12-02 |
| 2 Tests | The dependency check failed on both seeded copies (an HTTP client, the GL renderer) and passes the real tree; its guard against an empty listing needs Slint's software renderer in the list |
| 3 Quality | Both scripts follow `mobile-check-no-vault.sh` (strict mode, `fail`, `SRC_DIR`); shellcheck clean; the YAML only calls scripts |
| 4 Security | The check reads the resolved tree, so a client brought in by another crate is caught. `cargo tree --target` for Windows needs no installed Windows target (checked: none here, it ran) |
| 5 Performance | The PR gate gains one `cargo tree` pair (seconds); the 2-3 minute fat-LTO build runs nightly only |
| 6 Consistency | `scripts/ci/README.md` lists both scripts and the new job; the package note and the 15 description agree on the dialog requirements |
| 7 Architecture | ADR 012 (software renderer only) is now enforced in CI, not only by the manifest |

No findings.
