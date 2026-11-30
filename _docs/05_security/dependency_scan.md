# Dependency Scan

**Date**: 2026-11-30
**Scope**: every manifest in the repository

| Ecosystem | Manifest / lockfile | Tool | Result |
|---|---|---|---|
| Rust (server, workers, desktop, sync-core, vault-core) | `src/Cargo.lock` | `cargo deny --locked check advisories` (cargo-deny, RustSec DB of 2026-11-30) | **FAILED**: 1 new vulnerability, 1 stale ignore |
| Web (Svelte 5) | `src/web/bun.lock` | `bun audit` (bun 1.4.5) | No vulnerabilities (302 packages) |
| Mobile (Flutter) | `src/mobile/pubspec.lock` | `flutter pub get --enforce-lockfile` (pub.dev advisories) | No advisories reported |

## Findings

| # | Package | Advisory | Severity | Reachable here? | Fix |
|---|---|---|---|---|---|
| D1 | `curve25519-dalek 5.0.0` (via `ed25519-dalek 3.0.0` ← `openidconnect 4.1.0` ← `sunnycloud-identity`, and `sunnycloud-daemon`) | [RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620) — wrong scalar multiplication on the AVX-512 backend | Low (in practice) | No. The AVX-512 backend is used only with `--cfg curve25519_dalek_backend="avx512"` or `target-cpu=native` / `+avx512ifma`. `src/.cargo/config.toml` sets only Android link flags; no `RUSTFLAGS`/`target-cpu` in `deploy/`, `.github/`, `scripts/`. Worst case for Ed25519 is a valid signature rejected, not a forgery. | `cargo update -p curve25519-dalek` to `>=5.1.0`. Until then the CI supply-chain job (`cargo deny check advisories`) is red. |
| D2 | `basic-toml` | RUSTSEC-2026-0374 ignore in `src/deny.toml:9` | Low (hygiene) | The crate is no longer in the lockfile (`advisory-not-detected`). | Delete the ignore entry. |

## Accepted risks already recorded in `src/deny.toml`

| Advisory | Package | Why it is acceptable | Expires |
|---|---|---|---|
| RUSTSEC-2023-0071 (Marvin timing attack) | `rsa 0.9.10` via `openidconnect` | Only RSA **signature verification** with the identity provider's public key (RS256 ID tokens). The attack needs a private-key decrypt/sign oracle, which sunnycloud never runs. | 2027-02-04 |
| RUSTSEC-2026-0543 / -0370 / -0371 / -0372 | `chrono`, `zbus` chain | Unmaintained, no fix; no attacker-controlled parsing | 2027-02-17 |

The RSA crate is the **only** RSA code in the dependency tree (`cargo tree -i rsa`: `openidconnect` → `sunnycloud-identity` → `sunnycloud-server`). See `security_report.md` § RSA exposure.
