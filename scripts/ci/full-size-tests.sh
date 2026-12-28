#!/usr/bin/env bash
# Runs at full size the 13 tests that every other run makes shorter (owner decision D89, 2026-12-28): their repetitions or
# data are larger with SUNNYCLOUD_FULL_TESTS set. What the short versions miss:
# _docs/02_task_plans/rust-full-test-run-time/long_tests.md. Nightly in CI (job full-size-tests); by hand on a laptop.
# Needs DATABASE_URL (a throwaway PostgreSQL 18), cargo-nextest and the media tools (ffmpeg, vipsthumbnail).
set -euo pipefail

tag="[full-size-tests]"
cd "$(dirname "${BASH_SOURCE[0]}")/../../src"

tests=(
  fifty_concurrent_commits_feed_each_seq_once_in_order_one_hundred_times
  ds02_lists_in_ten_default_pages_in_name_key_order_clamps_the_limit_and_refuses_bad_targets
  ten_thousand_guesses_get_one_answer_and_trip_the_address_limit_at_call_101
  ten_thousand_tokens_are_strong_distinct_uniform_and_never_stored_or_logged
  it_07_9_purger_drains_every_hook_in_order_and_finalizes_last
  it_07_10_a_failure_at_each_hook_and_at_finalize_is_logged_and_the_purge_resumes
  with_a_delay_after_the_lock_the_second_demotion_waits_and_exactly_one_passes
  concurrent_redemptions_of_one_invite_create_exactly_one_account_and_the_losers_leave_no_row
  session_reaper_racing_commit_upload_has_exactly_one_winner_each_round
  fifty_writers_over_a_hundred_rounds_with_rollbacks_stamp_each_integer_once
  invariants_hold_under_random_failures
  whatever_three_people_do_at_once_all_end_with_the_servers_workbook
  a_long_saturating_clip_comes_out_at_most_10_mbit_and_compliant
)
filter="$(printf ' | test(/(^|::)%s$/)' "${tests[@]}")"
packages=(sunnycloud-tree sunnycloud-sharing sunnycloud-admin sunnycloud-identity sunnycloud-transfer
  sunnycloud-sync-feed sync-core-proto sunnycloud-excel decoder-runner)

log="$(mktemp)"
trap 'rm -f "$log"' EXIT
SUNNYCLOUD_FULL_TESTS=1 cargo nextest run --locked --no-fail-fast --color never --run-ignored all \
  "${packages[@]/#/--package=}" -E "${filter# | }" 2>&1 | tee "$log"
# A renamed test would otherwise drop out of the nightly run without a word.
grep -Eq "Summary .* ${#tests[@]} tests run: ${#tests[@]} passed" "$log" ||
  { echo "$tag FAILED: not all ${#tests[@]} tests ran; was one renamed?" >&2; exit 1; }
echo "$tag OK: ${#tests[@]} tests at full size"
