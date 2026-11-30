---
kind: queue-item
order: 400
source: found in batch 149 (AZ-3936 AC-1 two-provider case, parent)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on:
created: 2026-11-30
scanned:
---
# A half-configured sign-in provider is dropped without a word

## Problem
`IdentityConfig::from_settings` builds a provider only when all of its keys are set
(`src/components/01_identity/src/config.rs:59-90`), and `IdentityConfig::validate` (`config.rs:131`) checks only the
providers it built. So `github_client_id` without `provider_github_client_secret` (or an OIDC issuer without its
client id) starts the api normally and the provider is simply missing from `GET /auth/providers`. The comment at
`config.rs:57` says a half-configured provider "is reported by `ApiSettings::validate` through the keys it lacks"; it
is not. Seen on 2026-11-30: the `github-oidc` test variant first set the secret as a plain variable (secrets are read
only from a file, `src/shared/config/src/bind.rs` `read_secret`), the api started healthy and listed OIDC only.

## Outcome
A provider whose keys are partly set refuses the start with `MissingRequired` naming each missing key, the way
`check_apple` already does for Apple's own keys; the `lib.rs` Rules line on where a secret comes from says file only.

## Code sections
`src/components/01_identity/src/config.rs`, `src/shared/config/src/lib.rs` (Rules), 01 config tests.

## Acceptance checks
`github_client_id` alone, `provider_github_client_secret` alone, and an OIDC issuer without a client id each refuse
the start with the missing keys named; both keys set start normally and list the provider.

## Needs
none

## Constraints
none
