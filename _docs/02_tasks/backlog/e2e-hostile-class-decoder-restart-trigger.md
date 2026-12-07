---
kind: queue-item
order: 500
source: found in batch 155 (AZ-4427 worker)
origin: agent
severity: low
depends_on: []
status: blocked
blocked_on: D20 (owner 2026-12-02: no infra or integration-layer test work; parked, not deleted)
created: 2026-12-01
scanned: 2026-12-07
---
# The e2e hostile-class decoder restart case has no way to make the runner exit

## Problem
Note 2026-12-02 (AZ-4457): `it_watchdog.rs` was deleted, so no decoder container case proves the restart now; the third outcome below (remove the case, name H3 as the proof) is gone.

`tests/consumer/suites/media/test_media_pipeline.py:141` (`test_a_hostile_class_decoder_exit_is_restarted_by_compose`)
is skipped with `NO-SERVICE`. The skip is not about the restart policy (AZ-4427 added `restart: unless-stopped` to both
decoder services): `tests/` has no fixture that makes the shipped decoder exit hostile-class. The decoder test document
(`10_decoder/tests.md:178`) records a measured `LimitExceeded{pixels}` with a restart for a 30000x30000 PNG on the
release image (a header-valid file that inflates to 2.7 GB and is a few MB on the wire), so an oversized-PNG fixture in
mediakit may be enough, without the `test-freeze` image. Killing the runner
from outside would be a different test: `docker kill` marks the container as stopped by hand and `unless-stopped` does not
restart it (see the note at `src/decoder/tests/container/decoder.rs:317-319`). Only the H3 suite (`it_watchdog.rs`)
proves the restart today; `tests/README.md:170` and `_docs/_process_leftovers/2026-11-24_az-3661-not-run-legs.md` still
list the case as NOT-RUN.

## Outcome
Either an oversized-PNG fixture (the first thing to try) or an e2e-ctl action that makes the runner exit from inside the
container (an image that carries a trigger, such as `test-freeze`), so the case runs and `hello` answers again within 30 s; or the
case is removed and the H3 suite is named as the proof in `tests/README.md` and the leftover file.

## Code sections
`tests/consumer/suites/media/test_media_pipeline.py`, `tests/tools/e2e-ctl/`, `tests/compose.test.yml`, `tests/README.md`,
`_docs/_process_leftovers/2026-11-24_az-3661-not-run-legs.md`.

## Acceptance checks
The case runs and passes, or it is gone and the documents say where the restart is proved.

## Needs
Owner choice between the two outcomes (the first adds a harness action and an image with a trigger).

## Constraints
No change to the production decoder image for a test.
