# Code Review Report
**Batch**: AZ-4018_vault_acceptance_review_package, AZ-3928_vault_integration_suite | **Date**: 2026-12-16 | **Verdict**: PASS

## Findings

None open. Found and fixed before this report:

| # | Severity | Category | File | Title |
|---|----------|----------|------|-------|
| 1 | Medium | Bug (test) | `src/server/tests/vault_support/mod.rs` | The search through all tables saw text only. A vault's name left readable in the header, which is stored as bytes, would not have been found. It looks for the bytes too now, and the test first shows that the search finds a name that is there |
| 2 | Low | Performance | `src/Cargo.toml` | The crate's own tests of large files ran unoptimised: the ciphers are generic code and so are not compiled as a dependency. `opt-level = 1` for this crate: 41 s became 7 s |
| 3 | Medium | Bug (gate) | `scripts/ci/layering.py` | The rule "no system randomness in the vault core" looked at features of other crates. It resolves the one crate now |

## Checked

- **Spec**: each criterion has evidence or a stated deviation (batch report, AC Coverage).
- **Architecture**: `vault-core` is a development dependency of the server's tests only; the server itself still cannot link it
  (`layering.py`), and the test is compiled only with the feature `vault`.
- **The test plays both sides honestly**: the devices use only public calls of the crate and the HTTP interface. The one thing
  done behind the server's back is what a hostile or restored server would do: write the old header into its table.
- **Review package**: it says in its first line that the review has not started, and what is missing for it.
