---
kind: queue-item
order: 500
source: found in batch 145 (AZ-4008 review and cumulative review 143-145)
origin: agent
severity: medium
depends_on: []
status: claimed
loop: 1
blocked_on:
created: 2026-11-29
scanned: 2026-12-12
---
# Each app shows its third-party attributions, the EFF wordlist first

## Problem
The vault passphrase generator ships the EFF large wordlist under CC BY 4.0 (owner decision D13), and the licence
requires an attribution line wherever the list is used (`src/vault-core/data/eff_large_wordlist.LICENSE.md`;
`contracts/19_vault_core/vault_core_api.md`, licence duty: 16 web, 17 Android, 18 iOS). No component doc or task of
16, 17 or 18 has a licences screen, and the repository has no third-party notices file (ADR-011 Notes also asks for the
Slint GPL text there). Without a consumer the attribution never ships.

## Outcome
One third-party notices source in the repository (generated or written, one entry per item with its licence text or
link), and a licences screen or page in each app that shows it, the EFF line among them, before the vault (v1.2) ships.

## Code sections
`_docs/02_document/components/16_web_app/description.md`, `17_android_app/description.md`, `18_ios_app/description.md`;
the repository root (notices file); ADR-011 Notes.

## Acceptance checks
Each app's licences screen lists the EFF large wordlist with the attribution line of the licence file; a CI check fails
when an item of the notices source is missing from an app's build.

## Needs
none (ADR-011's legal review before the App Store stays separate)

## Constraints
Due before the vault page ships (E-26/n01 and the mobile vault tasks).

## Decisions

### D36: what the notices list and how they are made (needs attention; decided 2026-12-12: A, operator "A: generate full list")

Evidence: duty `src/vault-core/data/eff_large_wordlist.LICENSE.md:19-26`, `contracts/19_vault_core/vault_core_api.md:69`;
ADR-011 Notes (`adr/011_agpl-licence-with-app-store-exception.md:71`); licence allowlist `src/deny.toml:20-61`; mobile font
asset unshown `src/mobile/pubspec.yaml:22-23`; settings sections `components/17_android_app/description.md:53`; build
scan precedent `src/web/tests/vault.test.ts:18`; Gradle libraries `src/mobile/android/app/build.gradle.kts:87-89`.

| Option | Reversible | If wrong | Standard | Cost | Automation |
|---|---|---|---|---|---|
| A generated per build + short hand-written file | yes (build time only) | a licence breach, not a leak | `cargo-about` (same data as cargo-deny), Flutter `LicenseRegistry`/`showLicensePage`; web closure script is our own | one pinned tool, seconds per crate graph, `about.toml` beside `deny.toml` | new crates and packages by themselves; a new embedded data file or font needs a hand entry |
| B one hand-written file (EFF, Slint, fonts) | yes | omits the MIT/BSD/Apache notices of hundreds of shipped packages | own list | none | every dependency change by hand; nothing detects staleness |

Simplest alternative: B; it lost because the shipped builds carry code whose licences require their notice.
Second opinion (Opus, read-only, 2026-12-12): **agrees** with A; adds that licence text must render as plain text on the
web (no `{@html}`), and that the EFF line is required exactly when a build contains the wordlist (marker check).

