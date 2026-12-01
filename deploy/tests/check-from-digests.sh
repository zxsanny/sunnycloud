#!/usr/bin/env bash
# AZ-4430: the FROM-digest check of lint.sh accepts a pinned build-argument base and still rejects an unpinned FROM.
# Plants Dockerfiles in a temp dir (never the real tree); needs no docker.
set -euo pipefail
# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
# shellcheck source=from-digests.sh
source "$(dirname "${BASH_SOURCE[0]}")/from-digests.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
DIGEST='debian:trixie-slim@sha256:a72b4433de1cf7d6bae0c4cee74d0547f58601a643b3375f070c51600d63b6b2'

# expect <accepted|rejected> <name>: the Dockerfile $tmp/<name> is checked in a subshell with fail() counting.
expect() {
  local want="$1" name="$2" out got
  out="$(FAILS=0; check_from_digests "$tmp/$name" 2>&1; echo "failures=$FAILS")"
  if [[ "$out" == *"failures=0" ]]; then got=accepted; else got=rejected; fi
  if [[ "$got" == "$want" ]]; then pass "$name $want"; else fail "$name was $got, wanted $want: $out"; fi
}
plant() { printf '%b' "$2" > "$tmp/$1"; }

# Arrange / Act / Assert per case (plant, expect)
plant digest "FROM $DIGEST AS base\nFROM base AS next\n"
plant unpinned "FROM debian:trixie-slim AS base\n"
plant arg_to_stage "ARG B=base\nFROM $DIGEST AS base\nFROM \${B} AS next\n"
plant arg_to_stage_bare "ARG B=base\nFROM $DIGEST AS base\nFROM \$B AS next\n"
plant arg_to_digest "ARG B=$DIGEST\nFROM \${B} AS next\n"
plant arg_to_unpinned "ARG B=debian:trixie-slim\nFROM \${B} AS next\n"
plant arg_to_later_stage "ARG B=later\nFROM \${B} AS next\nFROM $DIGEST AS later\n"
plant arg_without_default "ARG B\nFROM \${B} AS next\n"
plant arg_undeclared "FROM \${B} AS next\n"
plant unpinned_after_pinned "FROM $DIGEST AS base\nFROM alpine:3 AS tool\n"
for case_name in digest arg_to_stage arg_to_stage_bare arg_to_digest; do expect accepted "$case_name"; done
for case_name in unpinned arg_to_unpinned arg_to_later_stage arg_without_default arg_undeclared unpinned_after_pinned; do expect rejected "$case_name"; done

# The real decoder Dockerfile (FROM ${TEST_STUBS_BASE}, default `runtime`) passes.
expect_real="$(FAILS=0; check_from_digests "$REPO_ROOT/deploy/docker/decoder.Dockerfile" >/dev/null 2>&1; echo "$FAILS")"
if [[ "$expect_real" == 0 ]]; then pass "decoder.Dockerfile accepted"; else fail "decoder.Dockerfile rejected"; fi
finish
