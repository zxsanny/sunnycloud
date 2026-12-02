# Deploy lint accepts the decoder build-argument base

**Task**: AZ-4430_deploy_lint_decoder_arg_base
**Name**: Deploy lint accepts the decoder build-argument base
**Description**: The lint accepts a pinned build-argument FROM and still rejects an unpinned one
**Complexity**: 1 points
**Dependencies**: AZ-3741
**Component**: deploy lint
**Tracker**: AZ-4430
**Epic**: AZ-3621
**Note**: REMOVED 2026-12-02 (AZ-4457, owner decision 2026-12-02; `_docs/02_document/tests/gap-decisions.md` row 38): `deploy/tests/lint.sh` was deleted; the Dockerfile FROM-digest check now runs as a no-Docker step of the `supply-chain` CI job.
**Ref**: backlog `deploy-lint-decoder-dockerfile-arg-base`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `deploy-lint-decoder-dockerfile-arg-base`

## Problem
`deploy/tests/lint.sh:12-21` requires every `FROM` to be a pinned digest; `deploy/docker/decoder.Dockerfile` has
`FROM ${TEST_STUBS_BASE}` (the test-stubs stage, its base passed by `scripts/ci/decoder-suite.sh`), so the lint fails on
the tree as it is (pre-existing, found while checking `api.Dockerfile`).

## Outcome
The lint accepts a build-argument base whose default (or every caller) is a pinned image, or the stage is restructured;
the lint passes on the tree.

## Code sections
`deploy/tests/lint.sh`, `deploy/docker/decoder.Dockerfile`, `scripts/ci/decoder-suite.sh`.

## Acceptance checks
`deploy/tests/lint.sh` passes; an unpinned `FROM image:tag` still fails it.

## Needs
none

## Constraints
none
