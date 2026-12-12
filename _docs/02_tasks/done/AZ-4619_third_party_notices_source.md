---
loop: 1
branch: dev
---
# Third-party notices source: cargo-about, hand-written entries, check script

**Task**: AZ-4619_third_party_notices_source
**Name**: Third-party notices source
**Description**: One notices source for every app: cargo-about renders the licences of the Rust crates one app links, hand-written entries cover what no tool sees, and a check fails when a built notices file lacks a hand-written entry of its app
**Complexity**: 3 points
**Dependencies**: None
**Component**: cross-cutting (build and CI)
**Tracker**: AZ-4619
**Epic**: none (backlog item `apps-show-third-party-attributions`, owner decision D36)
**Ref**: `_docs/02_task_plans/apps-show-third-party-attributions/`

## Problem

No app ships its third-party notices. Owner decision D36 (2026-12-12): generate them in full per build, plus a short
hand-written set for items no package manager knows.

## Outcome

- `licences/` at the repository root: `about.toml` (cargo-about; `accepted` = every licence `src/deny.toml` allows,
  build and dev dependencies ignored), `about.hbs` (plain text, unescaped), and `extra/<name>.txt`, one per hand-written
  entry: a header (`apps:` the apps that show it; `title:`) and the entry text. Entries: the EFF large wordlist (web,
  mobile; the attribution line of `src/vault-core/data/eff_large_wordlist.LICENSE.md` verbatim), Manrope (mobile; the
  bundled OFL text), the Android libraries (mobile: JNA, AndroidX WorkManager and its AndroidX dependencies,
  rustls-platform-verifier's Android part, with the Apache 2.0 text).
- `cargo-about` 0.9.3 pinned in `scripts/ci/install-tools.sh` (SHA-256 of the release asset).
- `scripts/licences/notices.sh APP OUT -- <cargo-about args>`: the Rust notices of one crate graph (`--locked --offline`,
  so the result depends only on the lock file and the fetched crates) followed by the hand-written entries of APP.
- `scripts/licences/check-notices.sh APP FILE`: fails, naming the entry, when FILE lacks the first text line of a
  hand-written entry of APP, or has no generated Rust entry.

## Acceptance Criteria

**AC-1: Rust notices per crate graph**
Given `mobile_backup` with feature `uniffi` for an Android target
When `notices.sh mobile` runs
Then the output lists every licence of that graph with the crates that use it, as plain text (no HTML entities)

**AC-2: Hand-written entries per app**
Given the entries of `licences/extra/`
When `notices.sh web` and `notices.sh mobile` run
Then each output holds exactly the entries whose `apps:` names that app, the EFF line in both

**AC-3: Check fails on a missing entry**
Given a notices file without the EFF entry
When `check-notices.sh web FILE` runs
Then it exits non-zero and names the EFF entry; on the complete file it exits 0

**AC-4: Unknown licence fails loudly**
Given a crate whose licence `about.toml` does not accept
When `notices.sh` runs
Then it fails (cargo-about's own error), and the fix is the same entry as in `src/deny.toml`

## Constraints
Nothing fetched at render time beyond what cargo already fetched (`--offline`). No secrets.
