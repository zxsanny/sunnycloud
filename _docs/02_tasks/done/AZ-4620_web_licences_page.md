---
loop: 1
branch: dev
---
# Web app: licences page with the generated third-party notices

**Task**: AZ-4620_web_licences_page
**Name**: Web licences page
**Description**: The web build emits `third-party-licences.txt` (npm runtime packages, the Rust crates of sync-core-wasm, the hand-written web entries); a public `/licences` page shows it as plain text
**Complexity**: 3 points
**Dependencies**: AZ-4619_third_party_notices_source
**Component**: 16 web app
**Tracker**: AZ-4620
**Epic**: none (backlog item `apps-show-third-party-attributions`, owner decision D36)
**Ref**: `_docs/02_task_plans/apps-show-third-party-attributions/`

## Outcome

- `src/web/scripts/build-wasm.sh` also writes `wasm/pkg/rust-licences.txt` with `scripts/licences/notices.sh web`
  for `sync-core-wasm` on `wasm32-unknown-unknown` (the WASM stage of `deploy/docker/api.Dockerfile` installs
  cargo-about and copies `licences/`).
- A Vite build plugin emits `third-party-licences.txt`: the npm packages reachable from `dependencies` of
  `package.json` (name, version, licence, licence file text), then `rust-licences.txt`. A build without
  `rust-licences.txt` fails with a message naming `build:wasm`. The dev server serves the same text.
- A public route `/licences` fetches the file and shows it in a `<pre>` as text (never as HTML); a link "Open-source
  licences" in the sign-in layout and on the account page.
- `src/web/ci/web-ci.sh` runs `check-notices.sh web` on the production build.

## Acceptance Criteria

**AC-1: The file is in every production build**
Given `bun run build` (web-ci, the release image, `mvp-web-deploy.sh`)
When it finishes
Then `dist/third-party-licences.txt` exists and `check-notices.sh web` passes on it (EFF line, Rust entries), and it
lists `svelte` and `@fontsource-variable/manrope` with their licence text

**AC-2: Page shows it as text**
Given the file contains `<script>alert(1)</script>`
When `/licences` renders
Then the text appears literally and no element is created from it

**AC-3: Reachable signed out and signed in**
Given a signed-out visitor on `/login` and a signed-in user on `/account`
When each follows "Open-source licences"
Then `/licences` opens without a sign-in redirect

**AC-4: Missing file**
Given the fetch fails
When `/licences` renders
Then it says the list could not be loaded (no blank page)
