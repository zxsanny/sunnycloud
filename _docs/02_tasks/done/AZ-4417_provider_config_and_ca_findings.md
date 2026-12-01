# Identity: half-configured providers refuse the start; a missing CA is a finding

**Task**: AZ-4417_provider_config_and_ca_findings
**Name**: Provider configuration refusals and CA findings
**Description**: A half-configured sign-in provider refuses the start with its missing keys named; 01's providers check keeps a CA build error and reports it as a Fail while every other doctor check runs
**Complexity**: 2 points
**Dependencies**: AZ-3684 (providers), AZ-4023 (the same pattern for 11's checks)
**Component**: 01 identity (+ 12 `lists.rs` registration)
**Tracker**: AZ-4417
**Epic**: AZ-3646 (E-15)
**Ref**: backlog `half-configured-provider-refuses-start`, `identity-providers-check-without-ca`, taken while every dependency-ready todo task waits for hardware (OPERATOR_TODO N1, N4, N5; Mac and iPhone later)

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `half-configured-provider-refuses-start`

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

## From backlog `identity-providers-check-without-ca`

## Problem
01's `IdentityProvidersCheck::new` builds a platform verifier, and `providers_check(...)?` in
`src/server/src/root/lists.rs` returns its error, so with no CA certificate loadable (an empty trust store or a bad
`SSL_CERT_DIR` / `SSL_CERT_FILE`) both `DoctorChecks` and `PreFlightChecks` fail to build: `doctor` and
`doctor --pre-flight` print no finding at all. AZ-4023 fixed the same pattern for its own checks (`ProbeTls` keeps the
build error and reports it as a Fail).

## Outcome
The providers check keeps the build error and reports it as a Fail naming the trust store; every other check still runs.

## Code sections
`src/components/01_identity/src/` (the providers check), `src/server/src/root/lists.rs` (`providers_check`).

## Acceptance checks
With `SSL_CERT_FILE` pointing at an empty file, `doctor` prints the other findings and one providers Fail naming the CA.

## Needs
none

## Constraints
none

## Status (batch 152, 2026-11-30)

- Half-configured provider: `IdentityConfig::from_settings` records the unset keys of every provider that has some
  but not all of its keys (`missing_provider_keys`); `validate` refuses each as `MissingRequired`, and `providers`
  only when no provider key is set at all. The gap was `serve` binding `ServeSettings` (the owners' start
  validation), which never ran `sc_config`'s own `check_sign_in_provider`: a half provider beside a whole one
  started silently. Proving tests: `tests/config.rs` (five refusal cases, the whole-provider case),
  `server/tests/doctor_preflight.rs::a_half_configured_provider_is_a_configuration_finding_naming_the_missing_key`.
- `sc_config` Rules: a secret is read only from a file; the variable and a config-file entry are never read.
- No CA: the providers check keeps the outbound client's build error (`SetupError::NoTrust`, "the api container
  trusts no CA") and reports one `Fail` naming `SSL_CERT_DIR` / `SSL_CERT_FILE`; `doctor --pre-flight` prints the
  key and volume checks beside it. Proving test:
  `doctor_preflight.rs::with_no_ca_loadable_the_other_checks_run_and_the_providers_check_fails_naming_the_ca`.
- Full `doctor` with no CA (review F1, closes backlog `doctor-without-ca-builds-every-check`): `IdentityAccounts`
  is its own service in `root/domain.rs`, and `DoctorChecks`, 02, 03 and 07 take it from there, so full `doctor`
  no longer builds 01's sign-in service (whose provider clients need a CA): it prints every check, one providers
  `Fail` naming the CA, and no `stack` finding. `serve` still refuses to start without a CA (the sign-in service
  is built for the API), and that refusal names the CA (`IdentityError::OutboundSetup` prints its cause). Proving
  tests: `doctor_findings.rs::with_no_ca_loadable_full_doctor_runs_every_check_and_the_providers_check_fails_naming_the_ca`,
  `serve_start.rs::with_no_ca_loadable_serve_refuses_naming_the_ca` (guards the unchanged refusal).
- Scope (review F4): the half-configured provider refusal binds `serve` only, like the `providers` rule;
  `ScopedSettings` drops it, so `admin setup-token|create|reset` and `admin invite` still run. Proving test:
  `command_config::tests::a_half_configured_provider_refuses_serve_but_not_the_invite_commands`.
- Remedy (review F7): only `SetupError::NoTrust` gets the CA remedy; a TLS or client builder error gets a generic
  one, and the finding's message carries the error with its causes. Proving test:
  `doctor::tests::a_client_fault_other_than_the_trust_store_keeps_its_cause_and_gets_no_ca_remedy`.
