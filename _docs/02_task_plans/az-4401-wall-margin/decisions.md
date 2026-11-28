# AZ-4401 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| D14 | The supervisor's wall watchdog trips at the sent `limits.wall` plus `decoder_cancel_grace` (`src/worker/src/slot_loop/watchdog.rs`), so the decoder's own `LimitExceeded{wall}` arrives first and is recorded permanent; a decoder that never answers is still cut, then given the grace (worst case wall + 2 x grace, 130 s for a photo) | reversible: yes, one field in `watchdog.rs` (`wall_trip`); if wrong: nothing worse than a slot held one grace longer by a silent decoder (09 `description.md` §3 step 4, §11); standard: the existing tier-2 key `decoder_cancel_grace` (09 `description.md:95`), no new key, no hard-coded duration (09 §6, `description.md:84`); critical resource: none named. Proven by `src/worker/tests/slot_loop_watchdog.rs` and the H2 stack case `test_it_09_11_the_decoders_wall_answer_just_after_the_photo_timeout_is_taken_and_ends_the_job` | restore `wall_trip = kind.wall()` | 2026-11-28 |
