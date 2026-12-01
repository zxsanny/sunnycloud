---
kind: queue-item
order: 400
source: found in batch 152 (AZ-4417 worker)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-11-30
scanned:
---
# A plain secret variable is refused, and the config's duplicate provider rules go

## Problem
A secret (key marked S) is read only from `SUNNYCLOUD_<KEY>_FILE` or `<secrets_dir>/<key>`. A plain
`SUNNYCLOUD_<KEY>` variable is accepted and silently ignored (`src/shared/config/src/bind.rs` `layer_environment`
inserts it; `bind` skips `layered` for secrets), which is how the `github-oidc` test variant first started without its
GitHub secret on 2026-11-30. Separately, `src/shared/config/src/section.rs:72-140` (`check_sign_in_provider`,
`check_public_url`) duplicates 01's rules and runs only for `load::<ApiSettings>`, never for `serve` or `doctor`
(`ServeSettings`, `command_config.rs` `owner_problems`).

## Outcome
A plain variable for a secret key refuses the start (`Unknown`-like, naming `SUNNYCLOUD_<KEY>_FILE`); the duplicate rules
are removed (01 owns them since AZ-4417) or `ServeSettings` runs them and 01's copy goes, one place only.

## Code sections
`src/shared/config/src/bind.rs`, `section.rs`, `src/server/src/command_config.rs`, helper 01 config doc.

## Acceptance checks
`SUNNYCLOUD_PROVIDER_GITHUB_CLIENT_SECRET=x` refuses the start naming the `_FILE` form; a half-configured provider is
refused once, with the same message for `serve` and `doctor`.

## Needs
none

## Constraints
none
