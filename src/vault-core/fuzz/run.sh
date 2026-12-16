#!/usr/bin/env bash
# Fuzzes one target of this folder with libFuzzer on the pinned stable toolchain: needs clang++, not cargo-fuzz and
# not nightly. Stops at the first panic, at an input that takes over a second and at 512 MiB of memory.
# usage: run.sh header|entry [SECONDS]     a finding is written to fuzz/artifacts/; add it to the tests as a case
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"
target="${1:?usage: run.sh header|entry [SECONDS]}"
mkdir -p "corpus/$target" artifacts
# The genuine header, file and name: the targets XOR the input over them, so zero bytes are no change. Without these the
# fuzzer stays at the first check, because it would have to guess a whole header.
zeros() { head -c "$1" /dev/zero; }
case "$target" in
  header) zeros 557 >corpus/header/genuine ;;
  entry)
    zeros 437 >corpus/entry/genuine-file
    { printf '\1'; zeros 162; } >corpus/entry/genuine-name
    ;;
esac
coverage=(-Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=4
  -Cllvm-args=-sanitizer-coverage-inline-8bit-counters -Cllvm-args=-sanitizer-coverage-pc-table
  -Cllvm-args=-sanitizer-coverage-trace-compares -Ccodegen-units=1)
host="$(rustc -vV | sed -n 's/^host: //p')"
RUSTFLAGS="--cfg fuzzing -Cdebug-assertions -Coverflow-checks ${coverage[*]}" CXX="${CXX:-clang++}" \
  CARGO_TARGET_DIR="$PWD/target" cargo build --release --target "$host" --bin "$target"
exec "target/$host/release/$target" "corpus/$target" -max_total_time="${2:-600}" -timeout=1 -rss_limit_mb=512 \
  -max_len=1024 -artifact_prefix=artifacts/ -print_final_stats=1
