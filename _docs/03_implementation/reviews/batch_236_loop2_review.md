# Code Review Report
**Batch**: AZ-4662_vault_refuses_plain_entries, AZ-4015_vault_vectors_ci_gate, AZ-4016_vault_fuzz_targets, AZ-4017_vault_perf_security_tests | **Date**: 2026-12-16 | **Verdict**: PASS

## Findings

None open. Found and fixed before this report:

| # | Severity | Category | File | Title |
|---|----------|----------|------|-------|
| 1 | Medium | Maintainability | `src/components/02_tree/src/publish.rs` | 508 lines. The checks of a name and of an entry moved to `vault_form.rs`, where the rest of the rule is; 492 now |
| 2 | Low | Bug (test) | `src/vault-core/src/tests.rs` | One of the 10,000 damaged headers was the genuine one: the bytes written over it were equal. Such a form is now skipped and another one made |
| 3 | Low | Maintainability | `src/components/20_vault_service/tests/vault/service_root_race.rs` | The race between a new folder and a new vault used a readable name, which the vault now refuses. It uses an encrypted one, which both outcomes accept |

## Checked

- **Spec**: every criterion has evidence or a stated deviation (batch report, AC Coverage).
- **The rule covers every way a name or a revision enters a vault**: a commit and each entry of a batch (`publish.rs`, after the
  parent is locked, so a folder that becomes a vault meanwhile is seen), a new folder and a rename (`service.rs`), an upload
  before its first block. A move into or out of a vault was refused before. Names the server makes (a conflict copy, a restore)
  start from a checked name.
- **The vault root keeps a readable name**: a rename looks at the vault of the parent, not of the node.
- **Security**: the server only compares lengths and an alphabet; it stores nothing new and the refusal holds no name. The
  code is the same for a name and an envelope, so it tells a client nothing it did not send.
- **Retries**: the code is final for web and desktop. The desktop marks the one file and goes on with the rest.
- **The second implementation** shares no code with the crate. The file it makes is compared on every CI run, so a change of the
  file, of the script or of the crate alone turns the job red.
- **Architecture**: `sc_names` knows the form of a name and nothing about keys; the server still does not depend on `vault-core`.
