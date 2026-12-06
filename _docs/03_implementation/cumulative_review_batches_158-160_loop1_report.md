# Cumulative review, batches 158-160 (loop 1)

Range `0dc4274..9f45174` (batch 158: AZ-4442 to AZ-4447; batch 159: AZ-4449 to AZ-4451; the AZ-4457 and AZ-4466 test removals
between them; batch 160: AZ-4509 decisions), one read-only pass by an independent agent, findings checked by the parent.
**Verdict: FAIL** (0 Critical, 1 High, 5 Medium, 6 Low; two more Medium found by the parent's CI parity run). The High is a missing port, not a defect in shipped code; it was fixed in
batch 161 before AZ-4510 was committed. Two Mediums are escalated to the owner.

Test removals (owner direction 2026-12-02): no business-logic acceptance check lost its only test without a recorded waiver.
The weakest spot: a few column defaults (quota `limit_bytes` NULL, counters 0, `nodes.seq` 0) are covered only by the general
"migration shape" waiver. Batch 160's numbers agree across ADR-019, cards D8-D14 and the specs.

| # | Sev | Title | Outcome |
|---|-----|-------|---------|
| 1 | High | No component-04 port hands the key ring out sealed, which D11 needs; 21 may not import 04 and `MasterKeyring` promises key ids only | Fixed in batch 161: `contracts::KeyringTransfer` (`contracts/04_blobstore/keyring-transfer.md`), implemented by AZ-4512; ADR-019, AZ-4510, AZ-4511, AZ-4512 and the `MasterKeyring` doc amended |
| 2 | Medium | Which database role creates the replication logins and slots (ADR-014 gives the API role DML only) | Escalated; owner 2026-12-05 (D16): "New narrow role": a NOLOGIN role with only `CREATEROLE REPLICATION` owns the functions (AZ-4518, ADR-019). Side finding: an SQL injection could insert an enrolled row; flagged in AZ-4511 (`revisit-security`) |
| 3 | Medium | The replication password is "never stored" yet must be re-sealed into every new bundle | Fixed: a fresh password is made at each re-seal (`ReplicationAccess::create` replaces it); AZ-4511, ADR-019, `environment_strategy.md`, ports doc |
| 4 | Medium | AZ-4520 built "could it take over now"; the description defers readiness to takeover | Fixed: moved to AZ-4522 |
| 5 | Medium | `src/shared/testdb/src/cluster.rs` `relax_durability` turns `fsync` off with `ALTER SYSTEM` on any server `DATABASE_URL` names | Escalated; owner 2026-12-05 (D15): "Refuse non-test servers"; the setup also resets the app role passwords, so the guard covers the whole setup. Built in the next batch |
| 6 | Medium | Rig and MVP runbooks call check scripts AZ-4457 deleted | Fixed: by-hand `caddy validate` and `docker compose config -q` steps; the rig compose step was run once and passes |
| 7 | Low | Caddyfile comments say the CSP copies are "checked"; AZ-4435 names `harness.spec.ts` | Fixed (comments only; file name corrected) |
| 8 | Low | ADR index shows ADR-019 as Proposed; the migrations row lists a serving-authority table | Fixed |
| 9 | Low | `backlog/wiring-flows-by-behaviour.md` still `ready` though its file was deleted | Fixed: `status: done` |
| 10 | Low | Waiver rows name deleted guards (`dependency_tree`, `crate_graph.rs`) | Fixed: rows 182, 192, 196 point at `layering.py` |
| 11 | Low | `depends_on` front matter of AZ-4522 to AZ-4525 disagrees with their Dependencies lines; AZ-4518 names the wrong owner of the tunnel route | Fixed |
| 12 | Low | Release or keep after a mass-delete freeze has no route or admin-page action | Fixed: stated as command line only in the copy slice (AZ-4514, AZ-4520, AZ-4521) |
| 13 | Medium | Coverage gate red: `08_media_jobs/src/job_repo.rs` 89.60% (floor 90%); the dead `explain_claim` left by AZ-4466 (its plan tests were removed, `gap-decisions.md:175`) | Found by the parent's CI parity run; fixed: the function and its export removed |
| 14 | Medium | `migrate_interrupted` assumed the newest migration alters an existing table; a create-only migration never waits | Found by the parent's CI parity run; fixed: the test holds a SHARE lock on sqlx's bookkeeping table, which every migration's insert waits on |

Not checked by the reviewer: builds, tests and coverage (the parent ran them in batch 161), and every one of the ~837 removed
tests line by line (sampled).
