# ADR-011: AGPL-3.0 licence with an App Store exception

- **Status**: Accepted
- **Date**: 2026-11-04
- **Deciders**: the project owner
- **Supersedes**: —
- **Superseded by**: —

## Context

The project ships a server, workers, desktop daemons and mobile apps, and publishes a worker image that contains ffmpeg with libx264, which are GPL. Draft 01 said "ship ffmpeg with x264, so the project is GPL-compatible" (decision D3). The second research round found that reasoning wrong: ffmpeg runs as a subprocess, and the GPL attaches to the ffmpeg layer, not to the Rust code, so the project licence is a free choice (`00_research/raw/b_ops_licence_scope.md` finding F3). The owner chose AGPL-3.0. The Apple App Store terms conflict with GPL-family licences, and precedent (Nextcloud iOS, Signal-iOS, Ente) is to ship on the store with an explicit exception from the copyright holders (finding F4).

- Acceptance criteria addressed: AC-63 (SBOM, signed images, weekly rebuild, 0 known HIGH/CRITICAL CVEs in the media libraries), AC-22 (a working install in 30 minutes needs a published, pullable worker image)
- Restrictions addressed: RESTRICT-29 (AGPL-3.0, App Store exception file, GPL ffmpeg/x264 with source offer, Slint GPL-3.0 compatible, licence file before the first outside contribution), RESTRICT-13 (no `libfdk_aac`, no nonfree), RESTRICT-12 (`cargo deny` blocking), RESTRICT-30 (build and release pipeline)
- Risks addressed: R18 (store policy, App Store plus AGPL needs consent of all copyright holders, no GPL crates in the iOS binary), R20 (GPL source offer for weekly images, codec patents), R19 (Windows signing needs the licence file)
- Research source: `_docs/00_research/raw/b_ops_licence_scope.md` § Findings table (F3, F4, F5) and § Licence matrix

The decision is non-trivial because three obligations interact: the network clause for operators, the GPL source offer for a published image, and the store exception, which only works if every copyright holder has agreed to it.

## Decision

We will license the server, workers, desktop daemons and apps under AGPL-3.0, add an App Store exception file, and meet the GPL obligations of the worker image with a published source offer.

Repository root holds `LICENSE` (AGPL-3.0) and `COPYING.iOS` (the exception: the copyright holders do not enforce the store-terms conflict); CI fails the `supply-chain` job when either is missing. The decoder image is built with `--enable-gpl --enable-libx264` and without `--enable-nonfree`; every build, including each weekly rebuild, publishes `decoder-sources-<version>-<yyyymmdd>.tar.zst` (tarballs, patches, recipe) and points to it from `/usr/share/doc/sunnycloud-decoder/SOURCE-OFFER.txt` and the OCI label `org.sunnycloud.source-offer`, plus `snapshot.debian.org` URLs of the exact Debian sources (x264 and others). The README carries the HEVC/codec patent note. Slint is used under its GPL-3.0-only option, which GPLv3 section 13 allows to combine with AGPL.

The iOS binary must contain no GPL-only crates beyond what the exception covers: `cargo deny check advisories bans licenses sources` runs on every PR with an allowlist for the iOS build. Outside contributions need a signed contributor licence agreement (CLA), not a DCO (owner decision, 2026-12-15): `CLA.md`, signed by a line in `CLA-SIGNATURES.md`, explained in `CONTRIBUTING.md`. Contributors keep their copyright; the owner may license contributions under any terms, commercial ones and the App Store exception included, and must also license them under the project's licence of the submission date. `CLA.md` is a draft (version 0.1): no outside pull request is merged before version 1.0 is in force.

## Alternatives Considered

| Alternative | Rejected because |
|-------------|------------------|
| MIT or Apache-2.0 | Compatible with every dependency in the licence matrix, so this is a policy rejection by the owner: no network copyleft, a hosted fork could stay closed |
| GPL-3.0 | No obligation for operators who modify and host the server (no network clause); draft 01 listed "GPL-3.0 or AGPL-3.0" and the owner chose AGPL (`06_component_fit_matrix.md` D3 and Round 2 changes) |
| Source-available (BSL-style) | Not OSI-approved: SignPath Foundation Windows signing is free only for OSI-licensed OSS and needs an OSI licence (`ci_cd_pipeline.md` D-1); also leaves Slint's GPL-3.0-only route unusable for the desktop apps |
| Proprietary | Same two blockers, plus self-hosters expect inspectable code; Slint would need its paid or royalty-free terms (`mve_round2.md` Slint licensing) |

## Consequences

### Positive

- Operators and forks must publish changes to a hosted service; the project is consistent with Nextcloud, Signal-iOS and Ente precedent.
- One licence covers the Rust code, the apps and the Slint settings window; SignPath eligibility is kept (R19).
- The source offer per build, weekly included, closes the gap a stale tarball would leave (R20 mitigated).

### Negative

- The exception depends on the consent of every copyright holder; one outside contribution without it can force a store pull, as VLC did in 2011 (R18, High).
- Some companies refuse AGPL, so adoption by them is closed.
- Every weekly rebuild produces a source tarball to store and attach, and anyone who republishes the image takes the same duty.
- A future proprietary build is not possible without relicensing or replacing Slint's GPL route.

### Neutral / Open

- `CLA.md` version 1.0 waits for a legal review. Its governing law is Ukraine (owner, 2026-12-15). Questions for the review: the Civil Code of Ukraine, article 1107, makes an agreement on intellectual property rights void unless it is in written (electronic) form, so is a line in a public Git file enough, or is a stronger electronic signature needed, and what about minors and employees; does section 2.3 cover the App Store exception; what the moral-rights waiver (section 2.4) is worth in Ukraine; what does code written with AI tools mean for the rights the licences rest on, in contributions and in the project's own code (Ukrainian copyright law 2811-IX, article 33, gives output generated without human creativity a separate, weaker right); is publishing the signers' names lawful.
- The CLA covers contributed code only. A commercial licence for the desktop apps still needs other Slint terms than GPL.
- HEVC decode patents in the shipped libheif and libde265 stay a distributor risk with no enforcement evidence found (R20, Low).
- Apple and Google developer accounts are open owner items (D-5).

## Evidence

- `_docs/00_problem/restrictions.md` § Hosting, licence and operations
- `_docs/02_document/tests/restriction-ids.md` § Hosting, licence and operations (RESTRICT-29)
- `_docs/02_document/deployment/ci_cd_pipeline.md` § PR gate (`ci.yml`) (`supply-chain` row); § Release artefacts; § Owner decisions this document depends on
- `_docs/02_document/deployment/containerization.md` § Images (Decoder: ffmpeg build; build checks; source offer)
- `_docs/02_document/deployment/deployment_procedures.md` (release checklist: source offer, `LICENSE`, `COPYING.iOS`)
- `_docs/02_document/risk_mitigations.md` § Risk Register (R18, R19, R20)
- `_docs/00_research/06_component_fit_matrix.md` § Decisions (D3); § Round 2 changes (Licence)
- `_docs/00_research/02_fact_cards/mve_round2.md` § MVE — Slint 1.18.1 (Licensing)

## Notes

Add the Slint GPL text to the third-party notices. Add the EFF large wordlist of the vault passphrase generator (CC BY 4.0, `src/vault-core/data/eff_large_wordlist.LICENSE.md`, owner decision D13, 2026-11-29) to the third-party notices, and before the first App Store submission confirm the licence of the 2016 file (CC BY 4.0 or 3.0 US) and whether CC BY 4.0 §2(a)(5)(C), no technological measures, allows an App Store build. Have the CLA and the exception wording checked by a lawyer before the first outside contribution and before the first App Store submission in v1.1.
