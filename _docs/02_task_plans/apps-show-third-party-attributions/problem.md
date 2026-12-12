# Each app shows its third-party licences, the EFF wordlist among them

Seeded from `queue_item.md` beside this file (loop 1, claimed 2026-12-12). The vault passphrase generator embeds the EFF
large wordlist (CC BY 4.0), whose licence requires an attribution line in every app that ships it; ADR-011 Notes ask for
third-party notices; and every app build also ships MIT, BSD, ISC and Apache code whose licences ask for their notice.
Today no app shows any. Owner decision D36 (2026-12-12, "A: generate full list"): each build carries its complete,
generated notices plus a short hand-written set for what no tool sees.

Split into three tasks (8 points together): AZ-4619 (the notices source, the generator and the check), AZ-4620 (web),
AZ-4621 (phone app). The desktop app is outside the item (its code sections name 16, 17, 18); it gets a backlog item.

## Code sections / UI locations for this loop

From the queue item: `_docs/02_document/components/16_web_app/description.md`, `17_android_app/description.md`,
`18_ios_app/description.md`; the repository root (notices source); ADR-011 Notes. In code: the web build
(`src/web/vite.config.ts`, `src/web/scripts/build-wasm.sh`, `deploy/docker/api.Dockerfile`, `src/web/ci/web-ci.sh`), the
web routes and account page, the phone app's Settings tab (`src/mobile/lib/src/ui/settings_screen.dart`) and its native
build and APK check (`scripts/ci/mobile-build-native.sh`, `scripts/ci/mobile-check-apk.sh`).

## Flagged concerns

| concern | policy / owner | status | severity |
|---------|----------------|--------|----------|
| Licence text of third-party packages is untrusted input on the web page | shown as plain text only, never as HTML | resolved (AC in AZ-4620) | Medium |
| The 2016 EFF file's licence version and CC BY 4.0's no-technological-measures clause in an App Store build | ADR-011 legal review before the first App Store submission | accepted-risk | Low |
| Desktop app (Slint GPL text) has no licences view | backlog item `desktop-shows-third-party-licences` | open | Low |

## Acceptance criteria

The item's two acceptance checks, split over the three task specs (counts of missing entries = 0 are the numeric
targets). Inherited project ACs: none.

## Expected I/O

Input: a production build of each app. Output: a notices text in the build whose hand-written entries for that app are
all present (the EFF attribution line verbatim from `src/vault-core/data/eff_large_wordlist.LICENSE.md`), and at least
one generated entry per package manager the app uses.
