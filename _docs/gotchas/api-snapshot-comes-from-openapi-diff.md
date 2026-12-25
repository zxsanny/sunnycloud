---
title: The API snapshot of the web app comes from `openapi_diff print`, not from `sunnycloud openapi`
applies_when: an API change needs a new src/web/openapi/openapi.json, or vault types are suddenly missing in the web app
source: 2026-12-25, loop 41 (19 type errors in vault files nobody touched)
---

**What happens**: `cargo run -p sunnycloud-server -- openapi` builds the server without the `vault` feature. Its document
lacks the vault routes, and the web app then fails with some 20 type errors in files nobody touched.

**Do**: in `src/web`:

    cargo run -q --locked --manifest-path ../Cargo.toml -p sunnycloud-http-api --bin openapi_diff -- print > openapi/openapi.json
    bun run gen:api

On rig `bun` is in `~/.cargo/bin`; there is no `bunx` (`bun node_modules/<tool>` instead).
