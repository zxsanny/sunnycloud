# Version gate: a configured update URL

**Task**: AZ-4416_version_gate_update_url
**Name**: Version gate update URL
**Description**: A typed config key for the client update URL, validated at start and passed to the version gate, so `min_client_version` can be raised and the 426 upgrade answer carries the URL
**Complexity**: 2 points
**Dependencies**: AZ-3804 (version gate), AZ-3935 (426 notice in the web app), AZ-3950 (web harness)
**Component**: 11 http_api (+ helper 01 config, 12 serve wiring)
**Tracker**: AZ-4416
**Epic**: AZ-3644 (E-21)
**Ref**: backlog `version-gate-update-url-config`, taken while every dependency-ready todo task waits for hardware (OPERATOR_TODO N1, N4, N5; Mac and iPhone later)

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `version-gate-update-url-config`

## Problem
The version gate refuses to start with `min_client_version` set unless `update_url` is an http(s) URL
(`src/components/11_http_api/src/version/gate.rs:69`), but `serve` passes `update_url: None`
(`src/server/src/serve/http.rs:51`) and no config key exists for it. So an operator can never raise the minimum client
version (AC-64, FT-P-79 step 3; AZ-3804), and the 426 upgrade path is reachable only in unit tests.

## Outcome
A typed config key for the update URL (validated at start, http(s) only), passed to the gate; the server starts with a
minimum version and that URL; FT-P-79 step 3's server half runs in the web harness
(`src/web/tests/e2e/web-errors.spec.ts`, leftover `2026-11-29_az-3935-not-run-legs.md`).

## Code sections
`src/server/src/serve/http.rs`, `src/shared/config/src/table.rs`, `src/components/11_http_api/src/version/`,
`_docs/02_document/helpers/01_helper_config.md` (or the config reference), `contracts/11_http_api/server_info.md`.

## Acceptance checks
With `min_client_version` above the web build and the URL set, the first call answers 426 with the URL; without the URL
the start is refused with a named key.

## Needs
none (the contract names the URL; check `server_info.md` for its meaning before choosing the key name)

## Constraints
none

## Status (batch 152, 2026-11-30)

- Key `update_url` (`Opt<Text>`, api) in `src/shared/config/src/table.rs` and helper 01; `serve` passes it to 11
  (`src/server/src/serve/http.rs`). `VersionGate::new` refuses an `update_url` that is not http(s) whenever it is set,
  and a minimum without one; both reasons name `update_url`.
- Server: `serve_start.rs` `a_minimum_with_an_update_url_starts_and_an_old_client_gets_426_with_that_url`,
  `a_minimum_without_an_update_url_refuses_naming_the_key`, `an_update_url_that_is_not_http_refuses_naming_the_key`;
  11: `version::config` two new cases.
- Web harness: FT-P-79 step 3 server half runs on api variant `version-gate` (written, not yet run on the stack).
- Docs: `server_info.md` 1.2.0 (open point 2 closed), `http_server.md` 1.6.1, helper 01 row, 12 description,
  `environment.md` Api variant row; leftover `2026-11-29_az-3935-not-run-legs.md` updated.
