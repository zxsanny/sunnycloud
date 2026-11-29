#!/usr/bin/env bash
# Container-level decoder suite (H3, AZ-3865, AZ-3866): builds the `test-stubs` variant on a decoder image that already
# exists, then runs the cases of src/decoder/tests/container with `--ignored` against both images. Nothing is pushed.
# The variant adds only a Rust build of the runner and the stub plus one thin layer: no second media build.
# usage: decoder-suite.sh RELEASE_IMAGE [NEXTEST_ARG...]    e.g. decoder-suite.sh sunnycloud-decoder:ci (the perf set takes no extra argument)
# DECODER_TEST_IMAGE   tag of the variant (default RELEASE_IMAGE-test, like the -test images of build-images.sh)
# DECODER_SUITE_THREADS  cases run in parallel (default 2; each starts its own container)
# DECODER_SUITE_SET    gate (default): every case except known_failure_*, measure_* and the perf cases pt_10_*;
#                      perf: the perf cases PT-10-1 and PT-10-3 on the release image only, one at a time (about 20 min),
#                      plus PT-10-2 when DECODER_REF_HOST=REF-CPU4 (it needs DECODER_DS05_BASE and DECODER_DS06_BASE).
#                      Their bounds count only with DECODER_REF_HOST=REF-CPU4; elsewhere each metric is printed with
#                      its verdict marked NOT-RUN(HW-REF) and PT-10-2 is not run. PT-10-1 also needs heif-enc
#                      (package libheif-examples) for its HEIC stand-ins.
# Needs docker, cargo-nextest and the host reference tools (scripts/ci/install-tools.sh media-tools).
# Every container the suite starts carries the label sunnycloud-suite=h3 and is removed at the end, also on failure.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
tag="[decoder-suite]"
image="${1:?usage: decoder-suite.sh RELEASE_IMAGE [NEXTEST_ARG...]}"
shift
test_image="${DECODER_TEST_IMAGE:-$image-test}"
threads="${DECODER_SUITE_THREADS:-2}"
set_name="${DECODER_SUITE_SET:-gate}"
cd "$repo_root"

remove_suite_containers() {
  local leftover
  leftover="$(docker ps --all --format '{{.ID}}' --filter label=sunnycloud-suite=h3)"
  if [ -n "$leftover" ]; then
    echo "$tag removing containers of the suite: $leftover"
    # shellcheck disable=SC2086 # ids are hex words
    docker rm --force --volumes $leftover >/dev/null
  fi
}
trap remove_suite_containers EXIT

# record() of the cases appends to CARGO_TARGET_TMPDIR, which is <target dir>/tmp.
records="${CARGO_TARGET_DIR:-$repo_root/src/target}/tmp/decoder-suite-records.txt"

if [ "$set_name" = perf ]; then
  if [ "$#" -gt 0 ]; then
    echo "$tag FAILED: the perf set takes no extra argument (got: $*)" >&2
    exit 2
  fi
  # Plain cargo test, not nextest: PT-10-3 idles for 10 minutes, longer than the nextest profile lets a test run.
  cases=(pt_10_1_ pt_10_3_)
  if [ "${DECODER_REF_HOST:-}" = REF-CPU4 ]; then
    cases+=(pt_10_2_)
  else
    echo "$tag PT-10-2 NOT-RUN(HW-REF): it runs only with DECODER_REF_HOST=REF-CPU4"
  fi
  cd src
  export DECODER_IMAGE="$image"
  container_tests=(cargo test --locked -p decoder-runner --test container -- --ignored)
  for case_prefix in "${cases[@]}"; do
    # Each prefix must name exactly one case, so that a renamed case fails here instead of running nothing.
    listed="$("${container_tests[@]}" --list "$case_prefix")"
    names=()
    while IFS= read -r line; do
      names+=("${line%: test}")
    done < <(printf '%s\n' "$listed" | grep ': test$' || true)
    if [ "${#names[@]}" -ne 1 ]; then
      echo "$tag FAILED: $case_prefix names ${#names[@]} cases, not one: ${names[*]:-none}" >&2
      exit 1
    fi
    echo "$tag running ${names[0]} against $image"
    "${container_tests[@]}" --exact --test-threads 1 --nocapture "${names[0]}"
  done
  echo "$tag OK: the perf cases ran; measured values and verdicts in $records"
  exit 0
fi
if [ "$set_name" != gate ]; then
  echo "$tag FAILED: DECODER_SUITE_SET is gate or perf, not '$set_name'" >&2
  exit 2
fi

echo "$tag building $test_image on $image"
docker build --file deploy/docker/decoder.Dockerfile --target test-stubs \
  --build-arg FEATURES=test-freeze --build-arg "TEST_STUBS_BASE=$image" --tag "$test_image" .

cd src
export DECODER_IMAGE="$image" DECODER_TEST_IMAGE="$test_image"
echo "$tag running the cases against $image and $test_image"
# Cases named known_failure_* assert the spec where the product does not meet it yet (a finding awaiting an owner
# decision, named in the case's comment; none today); cases named measure_* are too slow for the gate or only record
# values (the reason is in the case's comment). Both stay out of the gate; run them by name. The perf cases pt_10_* are the perf tier (DECODER_SUITE_SET=perf).
cargo nextest run --locked -p decoder-runner --run-ignored only \
  -E 'binary(container) & not test(/::known_failure_/) & not test(/::measure_/) & not test(/::pt_10_/)' \
  --no-fail-fast --test-threads "$threads" --success-output immediate --failure-output immediate "$@"
echo "$tag OK: every gated case passed; known_failure_*, measure_* and pt_10_* were not run (values recorded in $records)"
