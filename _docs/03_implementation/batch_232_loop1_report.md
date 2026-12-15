# Batch Report

**Batch**: 232
**Tasks**: AZ-4660_vault_limit_overhead, AZ-4661_vault_list_route
**Date**: 2026-12-15
**Tracker**: AZ-4660 and AZ-4661 In Testing with this commit
**Last cumulative review**: batches 228-230; the next one is due after batch 233

A vault takes a file of exactly 100 MiB, and a phone or browser that did not make the vault can find it.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4660_vault_limit_overhead | Done | `src/components/03_transfer/src/vault_limit.rs` and its tests | 3 unit, 4 on PostgreSQL | None |
| AZ-4661_vault_list_route | Done | `src/contracts/src/vault.rs`, `20_vault_service/src/{service,vault_repo}.rs`, `11_http_api/src/registry/vault/*` and the tests | service on PostgreSQL, route, real server | AC-2 corrected, see below |

## AC Coverage

| AC | Test |
|----|------|
| AZ-4660 AC-1 | `vault_limit::within_vault_limit_accepts_a_file_at_the_limit_at_every_chunk_size`; `vault_size.rs` (start, commit and batch at the bound) |
| AZ-4660 AC-2 | the same tests, one byte more |
| AZ-4660 AC-3 | `vault_limit::check_entry_passes_…`, `vault_size::a_raised_vault_limit_admits_101_mib_and_outside_a_vault_the_limit_does_not_apply` |
| AZ-4661 AC-1 | `service_header::find_vault_names_only_the_callers_own_vault`, `vault::http::the_list_has_the_accounts_vault_or_nothing` |
| AZ-4661 AC-2 | `server/tests/vault_http::the_list_names_the_accounts_vault_to_its_owner_only_and_refuses_device_tokens` |
| AZ-4661 AC-3 | `server/tests/vault_http::a_default_build_serves_no_vault_route`, `registry::vault::a_build_without_the_vault_slot…` |

**AZ-4661 AC-2 was changed while building.** It expected an empty list for a device token. The route's class `Session`
refuses device tokens, as on the other vault routes, and the desktop app has no vault access (E-29, out of scope). The test
on the real server showed the contradiction; the sentence was wrong, not the route.

## Code Review Verdict: PASS

The limit on the server is wider than 100 MiB by at most 25,600 bytes: a changed client could store a file that much
larger in a vault. It still counts against the account's quota. The client applies the exact limit (`begin_encrypt`).

## Test Suite

The complete local run of `ci_cd_pipeline.md` passed on 2026-12-15 with the changes of batches 231 and 232 together: the
static gates, lint, the vault crate natively (77 tests), in a browser engine (23 and 74 tests) and through UniFFI, licences,
4,315 workspace tests with the coverage gate (88.85%, every critical path above its minimum), and the server tests with the
features `vault` and `test-clock`.

## Commit

`[AZ-4660] [AZ-4661] Vault: 100 MiB files fit, devices find the vault`
