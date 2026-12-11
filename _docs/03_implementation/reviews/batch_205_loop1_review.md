# Code Review Report
**Batch**: AZ-3895, AZ-3896, AZ-3897, AZ-3898, AZ-3899, AZ-3900 | **Date**: 2026-12-11 | **Verdict**: PASS_WITH_WARNINGS

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | Medium (fixed) | Bug | `app/wires.rs` | A key typed between two messages could be overwritten by the older text |
| 2 | Medium (fixed) | Bug | `app/view.rs`, `model/settings.rs` | A change of one setting put the old number back while the user typed a new limit |
| 3 | Medium (fixed) | Bug | `ui/folders.slint` | At the smallest window size "Remove" of a held pair was outside the window |
| 4 | Low (fixed) | Bug | `app/dialog.rs`, `model/folders.rs` | Several clicks on "Choose folder…" opened several dialogs; a portal that cannot start was waited for for 25 s |
| 5 | Low (fixed) | Bug | `ui/rules.slint` | The line numbers ran apart from the text: the fixed-width font was not found by its general name |
| 6 | Low (fixed) | Maintainability | `Cargo.toml` | The program was linked to `libfontconfig`, which every build machine would have needed |
| 7 | Low | Test coverage | `app/` | No unit tests for the parts that only connect things; covered by the run by hand (owner rule of 2026-12-02) |

Rules taken out one at a time, and a test failed each time: the second question, its withdrawal with other numbers, no delete for a missing folder, one decision at a time, one server target, the marked line, no daemon text over the user's, the way back after a refusal, the warning after a sign-out, the old answer during a new sign-in. Two of these had no test before.
