# Feature assessment — loop 11 (AZ-4729)

Intent: `_docs/02_task_plans/android-vault-screens-no-pictures/queue_item.md` (Outcome, Acceptance checks) and F32 of
`_docs/00_research/raw/b_security.md:94`.

| angle | where intended | spec / test | status |
|---|---|---|---|
| Open vault: decrypted names | item Outcome | AC-1; Kotlin `the_vault_tab_makes_no_picture_while_it_is_shown_in_any_state`, Dart tab test (open) | covered |
| Unlock page with a typed passphrase | item Outcome | AC-1 (D1); Dart tab test (locked), Kotlin test after `lock` | covered |
| Recovery key | item Outcome | AC-3; Kotlin `the_recovery_key_stays_hidden_...`, existing `secrets_are_passed_through_...` | covered |
| Leaving the vault: another tab, sign-out | item Outcome | AC-2; Dart tab test (Backup tab); sign-out removes the tab (`app.dart:122-125`), so the screen's dispose sends `false` | covered |
| "Cleared when the vault locks" | item Outcome | D1: stays on while the tab is shown, the unlock page included; reversible | covered by decision |
| Recent-apps picture, screen recording, casting | item Problem | `FLAG_SECURE` covers all three (Android platform behaviour); checked at the smoke | covered |
| iPhone | out of scope | D57 | excluded |

Verdict: **COMPLETE**.
