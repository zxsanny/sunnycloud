# EFF large wordlist: source and licence

`eff_large_wordlist.txt` in this folder is the Electronic Frontier Foundation's large wordlist for random
passphrases, **unmodified**. `generate_passphrase` (feature `passphrase-policy`) draws its words from it; owner
decision D13 (`_docs/02_task_plans/az-4008-passphrase/decisions.md`).

- **Source**: <https://www.eff.org/files/2016/07/18/eff_large_wordlist.txt>, published with "EFF Dice-Generated
  Passphrases" (<https://www.eff.org/dice>); downloaded 2026-11-28 and 2026-11-29, the same bytes both times.
- **Size and checksum**: 108,800 bytes, 7,776 lines; SHA-256
  `addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e`, pinned by
  `src/passphrase/tests/word_list.rs`.
- **Licence**: © Electronic Frontier Foundation, Creative Commons Attribution 4.0 International (CC BY 4.0),
  <https://creativecommons.org/licenses/by/4.0/>, per <https://www.eff.org/copyright> (read 2026-11-28).
  Provided as is, without warranties (CC BY 4.0 §5).
- **Not verified**: EFF's licence wording when the file was published in 2016 (some projects record CC BY 3.0 US
  for it); the legal review before the first App Store submission (ADR-011) settles it, together with CC BY 4.0
  §2(a)(5)(C) (no technological measures that restrict recipients) for an App Store build.

## Attribution line for licences screens

Every app that ships `vault-core` with `passphrase-policy` (16 web vault page, 17 Android, 18 iOS) shows this
line on its licences screen:

> EFF large wordlist © Electronic Frontier Foundation, <https://www.eff.org/files/2016/07/18/eff_large_wordlist.txt>,
> licensed under CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>), unmodified, provided as is without
> warranties.
