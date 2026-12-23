# Security lite — loop 27 (AZ-4762, right-click menus of the Files page)

| Trigger | Hit |
|---------|-----|
| T1 sensitive path | no: only `src/web` |
| T2 sensitive content | yes: `hash` and `upload` in changed lines; no header, cookie, session or access rule |
| T3 size | yes: more than 1,000 lines outside tests (a part of them moved from the vault's code) |
| T4 dependencies | no |
| T5 carried finding | no |
| T6 stale audit | no: not a ship loop |
| T7 concern | no |
| T8 revisit row | no row of this loop |

Verdict: ESCALATE by size. Full audit of the diff: `security_report_loop27_files_context_menu.md`.
