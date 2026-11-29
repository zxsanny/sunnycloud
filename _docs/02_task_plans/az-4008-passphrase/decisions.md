# AZ-4008 decisions

## D13: which 7,776-word list the passphrase generator ships

**Needs attention because**: it is part of key generation for the vault, and the list's licence (CC BY) reaches every app that ships it, including an App Store build.
**Came up in**: implement batch 143, AZ-4008 worker; the spec's flagged concern (`_docs/02_tasks/todo/AZ-4008_passphrase_policy.md:113`, owner, open), `vault_core_api.md` open point 8.
**Decision**: `generate_passphrase` draws 6 words uniformly from "a fixed 7,776-word list" and every result must pass `check_passphrase` (AC-3); no document names the list, the separator or how its licence is recorded.

**Evidence**
- The check and the unbiased index draw exist (`src/vault-core/src/passphrase.rs`; 777,600 draws, chi-square p = 0.79; a modulo-biased control is caught); the generator waits for the list.
- Consumers of the list: AZ-4008 AC-3, AC-4 (`:50-58`); `components/19_vault_core/tests.md` IT-19-9, AT-19-1; `tests/blackbox-tests.md` FT-N-37; `tests/security-tests.md` NFT-SEC-41; `restrictions.md:27` (RESTRICT-33); `epics/E-29_vault_core.md`.
- A passphrase the user wrote down keeps working after any list change: `unlock` takes the string and does not run the policy (`components/19_vault_core/description.md:30`); the header stores Argon2 settings and salt, not words (`:42`).
- Licence: CC BY 4.0 per eff.org/copyright (read 2026-11-28); the FSF lists CC BY 4.0 as compatible with all GPL versions; CC BY 4.0 §2(a)(5)(C) forbids technological measures that restrict recipients, which an App Store build's DRM may count as; ADR-011 (`adr/011_agpl-licence-with-app-store-exception.md:71`) already requires a legal review before the first App Store submission. `cargo deny` sees crates only (`src/deny.toml`), not data files.

**Not verified**: EFF's 2016-era licence wording (some projects record CC BY 3.0 US); Apple's view of CC BY content in apps (Bitwarden's iOS app ships the same list through its SDK).

| | A: EFF large wordlist, byte for byte | B: EFF large, words only | C: Reinhold's original Diceware |
|---|---|---|---|
| What | the published file (108,800 B, SHA-256 `addd3553…903e`), one space between words, redraw when the check refuses (capped, then `Rng`) | the same words without the dice numbers (62,144 B) | the classic list |
| Reversible | yes: only generation uses the list; written-down passphrases keep working | yes | yes |
| If it is wrong | nothing measurable: 77.5 bits; 40,000 seeded passphrases all score 4; refusals only with a word repeated 5+ times (about 1e-15), handled by the redraw | same | fails AC-3: 52 one-character entries make an 11-character passphrase possible |
| Standard | KeePassXC and Bitwarden ship this list with a space by default | same words; a modified file under CC BY must say so | the original, but PGP-wrapped and short entries |
| Size | about 43 KB gzip | about 27 KB gzip | — |
| Automation | CI pins EFF's own checksum and checks 7,776 unique entries; manual: one attribution line per app, and the list joins ADR-011's legal review | CI pins our checksum; same manual steps plus a "modified" note | — |

**Simplest alternative**: C, the classic list; it fails AC-3.
**Recommendation**: A, decided by the simpler option: the published file is checked against EFF's own checksum with no modification notice.
**Second opinion**: agrees on the list, the space and the redraw; it prefers the byte-for-byte file over the worker's words-only copy, which the session now recommends.
**Outcome**: decided 2026-11-29 by the operator: A, the EFF large wordlist byte for byte (OPERATOR_TODO D13). Applied in batch 145 (AZ-4008 AC-3, AC-4, AC-5).
