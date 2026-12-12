---
kind: queue-item
order: 500
source: found in batch 145 (AZ-4008 review and cumulative review 143-145)
origin: agent
severity: medium
depends_on: []
status: blocked
blocked_on: D36 (what the notices cover and how they are produced; second opinion running 2026-12-12)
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
