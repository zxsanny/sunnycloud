---
loop: 1
branch: dev
---
# Desktop app: third-party notices file, linked from About

**Task**: AZ-4622_desktop_licences_notices
**Name**: Desktop licences notices
**Description**: The desktop release build writes the notices of the settings window's and daemon's crates; the About page opens the file
**Complexity**: 2 points
**Dependencies**: AZ-4619_third_party_notices_source
**Component**: 15 desktop settings window
**Tracker**: AZ-4622
**Epic**: none (backlog item `desktop-shows-third-party-licences`, owner decision D36)
**Ref**: `_docs/02_task_plans/desktop-shows-third-party-licences/`

## Outcome

- `scripts/ci/desktop-build-settings.sh` writes `OUT_DIR/third-party-licences.txt` (the settings window's crates, the
  daemon's crates, the hand-written desktop entries) and runs `check-notices.sh desktop` on it.
- The About page has a button "Open licences" that opens that file from the folder of the running program with the
  system's opener; a missing file is said on the page.
- `_docs/04_deploy/desktop_linux_package.md`: the package installs the file beside the programs.

## Acceptance Criteria

**AC-1: File from the build**
Given `desktop-build-settings.sh OUT_DIR`
When it finishes
Then `OUT_DIR/third-party-licences.txt` lists the Slint crates with the GPL-3.0 text and `check-notices.sh desktop` passes

**AC-2: Opened from About**
Given the file beside the program
When the user presses "Open licences"
Then the system opener gets that path

**AC-3: Missing file**
Given no file beside the program
When the user presses "Open licences"
Then About says the licence file is not installed, and nothing is opened
