# Cumulative review, batches 155-157 (loop 1)

Range `09542b5..e2a6ca1`; one read-only pass by an independent agent, findings checked by the parent.
**Verdict: PASS_WITH_WARNINGS** (0 Critical, 2 High, 5 Medium, 7 Low). The code seams are clean: the config tables, the key
lists in the docs and the tests agree with the code, and no removed key survives. The weak spots are bookkeeping.

| # | Sev | Title | Outcome |
|---|-----|-------|---------|
| C1 | High | `check-audit-sql.sh` and `migrate_interrupted` red since d073345, untracked for six batches | Leftover `_process_leftovers/2026-12-02_red-gates-since-d073345.md` with the failing commands; the fix touches a security audit guard, so it is the owner's call |
| C2 | High | Coverage gate not computed since batch 153; rotating load-sensitive failures | Same leftover (replay: quiet host, record a number); batch 157 ran no coverage |
| C3 | Medium | `mvp_exposure_review.md` quotes the old MVP CSP; no runbook step for the Caddy reload | Fixed: the string follows `csp.txt`; runbook line added |
| C4 | Medium | Dockerfile comments and `containerization.md` omit that a release-looking non-semver VERSION fails the build | Fixed: Dockerfile comments, `ci_cd_pipeline.md` § Release version |
| C5 | Medium | `command_config` key-group test scrapes `settings.` text (fragile coupling) | Backlog `command-config-key-groups-from-the-table` |
| C6 | Medium | Report understated the text-matching rows (all 10 rows plus eight sibling files pin source text) | Backlog item and batch 157 report corrected |
| C7 | Medium | New deploy guards (`check_csp_copy`, from-digests) not run in CI | Backlog `ci-runs-deploy-tests` extended, priority raised |
| C8 | Low | Zero rule has two owners (table for six keys; runner for the job timeouts) | Documented, accepted |
| C9 | Low | `01_helper_config.md:57` said "keys that have no range" for keys that have one | Fixed |
| C10 | Low | Stale leftover said the hostile-class exit cannot be produced | Fixed (points at the backlog item) |
| C11 | Low | Large-upload test helpers copied into split files | Backlog `large-upload-test-helpers-in-support` |
| C12 | Low | The zero-limit refusal is asserted three times (table, worker, decoder) | Accepted |
| C13 | Low | Folder removal behaviour only in code comments | Fixed: 16 description |
| C14 | Low | Three doc copies of the CSP are not checked | Accepted (they agree today) |

Nothing in the code blocks the next batch. Before it: the red gates need an owner (leftover above).
