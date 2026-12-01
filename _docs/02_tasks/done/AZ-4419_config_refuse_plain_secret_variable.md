# Config: a plain secret variable is refused

**Task**: AZ-4419_config_refuse_plain_secret_variable
**Name**: Refuse a plain secret variable
**Description**: A plain `SUNNYCLOUD_<KEY>` variable for a secret key refuses the start naming the `_FILE` form; sc_config's duplicate provider and public-URL rules are removed or run in one place only
**Complexity**: 2 points
**Dependencies**: AZ-3763 (sc_config), AZ-4417 (01 owns the provider rule)
**Component**: shared config helper (+ 12 command_config)
**Tracker**: AZ-4419
**Epic**: AZ-3623
**Ref**: backlog `config-refuse-plain-secret-variable`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `config-refuse-plain-secret-variable`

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

## Status (batch 153, 2026-12-01)

Built (worker, uncommitted):
- `sc_config` refuses a plain `SUNNYCLOUD_<KEY>` variable of a secret key with the new `Reason::SecretInVariable`; the problem's key is the variable name and its text names `SUNNYCLOUD_<KEY>_FILE`. It applies in every `load` and `load_keys` (serve, doctor, the CLI commands, worker, decoder, clients), as the unknown-variable rule does; the value never enters the message. An empty plain variable is refused too.
- `check_sign_in_provider` and `check_public_url` and their `ApiSettings` tests are removed; 01's `missing_provider_keys` and `check_public_url` are the one place. A half-configured provider is one refusal by the missing keys (`ServeSettings`, which `serve` and `doctor` share).
- Rules in `lib.rs` and the helper doc `01_helper_config.md` updated; the backlog pointer is dropped.
