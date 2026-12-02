# Remove the infrastructure tests, keep the business-logic tests

**Task**: AZ-4457_remove_infrastructure_tests
**Name**: Remove the infrastructure tests, keep the business-logic tests
**Description**: Delete the tests of the surrounding infrastructure; keep every test of our own logic and every CI gate
**Complexity**: 5 points
**Dependencies**: none
**Component**: tests and CI
**Tracker**: AZ-4457
**Epic**: AZ-3647

## Owner decisions (2026-12-02)
"I don't need infra tests. I need business logic tests, not integration layer tests. We're building a cloud engine ... test only our own core logic."
Delete: the Docker edge suite (`tests/consumer/suites/edge`) and the stack self-tests `test_sut_edge.py`, `test_isolation.py`; the Docker doctor suite
(`suites/doctor`, `compose.doctor.yml`, `doctor-proxy/`, `api-variants/doctor-*.yml`, the ctl entries); the `deploy/tests` checks and the CI steps that run
them; 23 of the 25 `scripts/ci/tests` scripts (keep `test-audit.sh` and `test-check-audit-sql.sh`); the 33 decoder container cases (hardening, GPU, perf) AND
the sandbox smoke (`check-decoder-seccomp.sh`, the `st_isolation` case); the perf tier (26 ignored Rust cases, 3 decoder perf cases, 5 consumer NOT-RUN cases,
`transfer-perf.spec.ts`, the `perf`/`lan`/`gpu` profile names); secrets-in-layers and rig loopback checks.
Keep: all Rust workspace tests (except the listed ones), the consumer API/CLI/media/worker/quota/share/sign-in/first-run suites, the 28 decoder media cases and
13 runner-logic cases, web vitest and Playwright, `tests/e2e`, the sync-core real-stack cases, `pipelines-large` tests (the job moves off the PR gate to nightly),
every CI gate (cargo audit/deny, clippy, fmt, audit-log SQL check, pinning). The Docker test stack stays (the kept suites need it).
Move: one CSP header assertion into the web Playwright suite BEFORE the edge test goes; the Dockerfile FROM-digest check into the `supply-chain` job as a no-Docker step.
Waivers: every acceptance criterion left without a test gets the waiver text of the proposal (owner approval = the answers above).

Proposal with the inventory, the CI table, the waiver table and the order of work: `_docs/02_document/tests/infra_tests_removal_proposal.md`.

## Acceptance criteria
- AC1 none of the listed files remains; nothing else is deleted; every kept suite still collects/compiles (`pytest --collect-only`, `cargo test --no-run`, vitest).
- AC2 CI: the `images` job is cut as the proposal says, `image-build` loses `api-test`/`worker-test`, `pipelines-large` moves to nightly, every gate stays; `check-pinning.sh` passes.
- AC3 the CSP assertion exists in the web Playwright suite and the FROM-digest check runs in `supply-chain` without Docker.
- AC4 docs: waiver rows in the traceability matrix, environment.md tiers, spec headers, READMEs and `ci_cd_pipeline.md` match; backlog items made moot are closed.
