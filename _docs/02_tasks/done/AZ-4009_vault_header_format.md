# Vault header format, serialisation and bounds validation before any Argon2 work [v1.2]

**Task**: AZ-4009_vault_header_format
**Name**: Vault header format and bounds
**Description**: Serialise and parse the vault header of `vault_format.md`, and reject unknown versions, malformed lengths and out-of-bounds KDF parameters with typed errors before any key derivation, so a hostile server cannot make a client spend time or memory
**Complexity**: 3 points
**Dependencies**: AZ-4004_vault_review_plan_spike, AZ-4005_argon2_s7_benchmark_spike, AZ-4007_vault_core_skeleton
**Component**: 19 vault_core [v1.2]
**Tracker**: AZ-4009
**Epic**: AZ-3645 (E-29)
**Ref**: E-29/c06

## Dependencies

### Document Dependencies
- `_docs/02_document/contracts/19_vault_core/vault_format.md` — produced by this task (vault header part).
- `_docs/02_document/contracts/19_vault_core/vault_core_api.md` — `HeaderMalformed`, `UnknownVersion`, `ParamsOutOfBounds{field}` (E-29/c04).
- Records of E-29/c01 (format freeze) and E-29/c02 (WASM and mobile caps).

## Problem

The header comes from an untrusted server, and its KDF parameters decide how much time and memory Argon2id takes. A header with `t = u32::MAX` or `m` of 64 GiB must fail at once, with no derivation (AC-61, NFT-SEC-41). Bounds: `t` 3 to 10, `m` from 64 MiB to the platform cap (512 MiB native, 128 MiB WASM and mobile), `p = 1`, salt 16 bytes, known `format_version` only.

## Outcome

- Header serialisation and parsing per `vault_format.md`; every structural problem is `HeaderMalformed`, an unknown version `UnknownVersion`, a bound violation `ParamsOutOfBounds{field}` naming the field.
- Bounds checked before any Argon2 work, with per-platform memory caps.
- The parser is the entry point of the header fuzz target (E-29/c13).

## Scope

### Included
- Field layout, lengths, version check, bounds table, platform caps (native 512 MiB; WASM, mobile and creation on every platform 128 MiB, D48).
- A test-only derivation counter and a counting allocator to prove "no Argon2 work".
- Test IT-19-5 and the structural part of IT-19-4.

### Excluded
- Key derivation, unwrapping and authentication (E-29/c07); file headers (E-29/c08).

## Acceptance Criteria

**AC-1: Rejected bounds cost nothing (IT-19-5, AC-61, NFT-SEC-41)**
Given structurally valid headers with t in {0, 1, 2, 11, 255, u32::MAX}, m in {63 MiB, 513 MiB, 64 GiB, u32::MAX KiB}, p in {0, 2, 4}, and format version 0, current + 1 and 0xFF (the salt has a fixed place in a header of fixed length, so a wrong salt length is AC-4)
When `unlock` and `create_vault` are called with them
Then each returns `ParamsOutOfBounds{field}` naming the field (version cases: `UnknownVersion`), with the derivation counter at 0, peak allocation below 8 MiB and elapsed time below 50 ms

**AC-2: Accepted bounds run exactly one derivation (IT-19-5)**
Given headers with t 3 and 10, m 64 MiB, 128 MiB and 512 MiB (native), p 1
When `unlock` runs on each
Then each runs exactly one derivation before any other result

**AC-3: Platform caps (E-29/c02)**
Given the WASM and mobile caps recorded by E-29/c02
When headers with m at the cap and at the cap plus 1 KiB are opened in the WASM and UniFFI builds
Then the cap is accepted and the cap plus 1 KiB is `ParamsOutOfBounds{field: m}` with no derivation; `create_vault` and `rewrap_header` refuse 128 MiB plus 1 KiB the same way in every build, native included (D48)

**AC-4: Structural errors (IT-19-4 structural part)**
Given headers truncated by 1 byte, extended by 1 byte, and empty
When they are parsed
Then each returns `HeaderMalformed`, and no error text contains a field value or secret

**AC-5: Chunk-size bound** — moved to AZ-4011 AC-6 (D49, 2026-12-15): the vault header carries no chunk size, only each file's header does

## Non-Functional Requirements

**Performance**
- Every rejection within 50 ms and under 8 MiB (IT-19-5).

**Reliability**
- The parser never panics on any input (fuzzed in E-29/c13).

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Rejected bounds table with counter and allocator | Typed error; 0 derivations; < 8 MiB; < 50 ms |
| AC-2 | Accepted bounds | One derivation each |
| AC-4 | Truncated, extended, empty headers | `HeaderMalformed` |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1 | WASM build in Node | Rejected bounds table | Same results as native | FT-N-16, NFT-SEC-41 |
| AC-3 | WASM and UniFFI builds | Cap and cap + 1 KiB | Accepted; rejected | AC-61 |

## Constraints

- The format is the one frozen by E-29/c01; any change bumps `format_version`.

## Risks & Mitigation

**Risk 1: Bound checked after a partial derivation**
- *Risk*: a refactor moves the check after allocation.
- *Mitigation*: AC-1's derivation counter and allocator run in CI.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| `revisit-security` Argon2 memory caps (D48, 2026-12-15): 128 MiB in WASM and on mobile and for every creation or rewrap, 512 MiB only to open on native. Answered while the iPhone unlock time was not proven; measure it and Chrome on Android before v1.2 ships | Owner | accepted, re-check before v1.2 | Medium |
| Whether the vault header carries a chunk size | Owner | decided 2026-12-15 (D49): it does not | Medium |
| `revisit-security` The header seal (D49): one keyed BLAKE3 under a key derived from the vault key, over the whole header; both wraps bind only the vault id. Our own combination of standard parts, as the `age` format does it | External review (v1.2) | accepted, reviewed before v1.2 | Medium |
| AC-3 in the WASM and UniFFI builds: the operations take the platform as an argument; the exports that pass it are AZ-4013 and AZ-4014, which check the cap and cap + 1 KiB there | AZ-4013, AZ-4014 | open | Low |

## Contract

This task produces/implements the vault-header part of the contract at `_docs/02_document/contracts/19_vault_core/vault_format.md`.
Consumers MUST read that file — not this task spec — to discover the interface.
