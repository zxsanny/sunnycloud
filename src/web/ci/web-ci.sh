#!/usr/bin/env bash
# The web job (AZ-3935): the same steps on a laptop and in CI. Needs bun (1.4.5, scripts/ci/install-tools.sh bun),
# wasm-pack and the wasm-bindgen CLI (scripts/ci/install-tools.sh wasm-pack wasm-bindgen), the Rust toolchain of
# src/rust-toolchain.toml with the wasm32-unknown-unknown target (cargo also builds 11's openapi_diff for the drift
# check). No Node: `[run] bun = true` in bunfig.toml makes Bun run the tools whose files start with
# `#!/usr/bin/env node`.
# usage: src/web/ci/web-ci.sh
set -euo pipefail

cd "$(dirname "$0")/.."

for tool in bun wasm-pack wasm-bindgen cargo-about cargo; do
  command -v "$tool" >/dev/null || { echo "[web] FAILED: $tool is not on PATH (scripts/ci/install-tools.sh bun wasm-pack wasm-bindgen cargo-about)" >&2; exit 1; }
done
echo "[web] bun $(bun --version), $(wasm-pack --version)"

echo "[web] bun install --frozen-lockfile"
bun install --frozen-lockfile

echo "[web] sync-core-wasm for the browser (wasm-pack, pinned Rust toolchain)"
bun run build:wasm

echo "[web] lint (eslint, prettier --check)"
bun run lint

echo "[web] typecheck (svelte-check)"
bun run typecheck

echo "[web] unit tests (includes the bundle scan of a real production build)"
bun run test

echo "[web] light browser specs (AZ-3671: one Chromium on the built app, the unit tests' fake servers, no stack)"
bun node_modules/@playwright/test/cli.js install --with-deps chromium
bun run test:ui

# Into a temporary folder, never src/web/dist: a local run must not touch a folder anything serves (AZ-4443).
echo "[web] production build"
web_build="$(mktemp -d)"
server_document="$(mktemp)"
trap 'rm -rf "$server_document" "$web_build"' EXIT
bun node_modules/vite/bin/vite.js build --outDir "$web_build" --emptyOutDir

# The third-party notices of the build (AZ-4620, owner decision D36): the hand entries and the Rust crates of
# build:wasm (check-notices.sh), and the npm packages, of which svelte is always one.
echo "[web] third-party-licences.txt lists the Rust, JavaScript and hand-written entries"
bash ../../scripts/licences/check-notices.sh web "$web_build/third-party-licences.txt"
if ! grep -q '^Used by: svelte ' "$web_build/third-party-licences.txt"; then
  echo "[web] FAIL: third-party-licences.txt has no JavaScript package entries (svelte missing)" >&2
  exit 1
fi

# Client drift (AC-10), in two halves: the snapshot is the server's document (11's route registry, the bytes of
# `sunnycloud openapi`), and the committed client is what the snapshot generates.
echo "[web] openapi/openapi.json is the server document (openapi_diff print of 11)"
# Not --quiet: the first build takes minutes and the CI watchdog stops a step that prints nothing for 120 s.
cargo run --locked --manifest-path ../Cargo.toml -p sunnycloud-http-api --bin openapi_diff -- print >"$server_document"
bun scripts/openapi-drift.mjs "$server_document"

echo "[web] generated client matches openapi/openapi.json"
bun run gen:api
git diff --exit-code -- openapi src/lib/api/generated

echo "[web] bun audit (high and above)"
bun audit --audit-level=high

echo "[web] the Word engine of the server (src/word): format, types, tests, bundle, audit"
bun node_modules/prettier/bin/prettier.cjs --config .prettierrc.json --check ../word/build.ts ../word/src ../word/tests
(
  cd ../word
  bun install --frozen-lockfile
  bun run typecheck
  bun test
  bun run build
  bun audit --audit-level=high
)

echo "[web] done"
