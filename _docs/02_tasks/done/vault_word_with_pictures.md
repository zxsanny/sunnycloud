---
loop: 47
branch: loop/47-vault-word-refused
---
# A Word file with a picture opens in a vault

**Task**: vault_word_with_pictures
**Name**: A Word file with a picture opens in a vault
**Description**: Every Word file of a vault with a picture, drawing, shape or chart in it was refused; now it opens and is saved.
**Complexity**: 1 point
**Dependencies**: AZ-4937
**Component**: 16 web_app (`src/word`, which the page shares with the Office process)
**Tracker**: none (short loop)

## Problem
The owner opened a `.docx` of a vault on 2026-12-27 and got an empty page: "This Word file cannot be edited here without losing a
part of it." The reason was not the file. `src/word/src/content.ts` called `Bun.hash` for each picture. On the server the engine runs
on Bun; for a file of a vault it runs in the browser, which has no `Bun`, so the check failed with "Bun is not defined" and counted as a refusal.

## Decision
The pictures are compared by their whole description instead of its hash. It works everywhere, and two pictures can no longer be
taken for the same one by a collision.

## Acceptance Criteria
**AC-1**: A `.docx` with a picture in a vault opens, is edited, saved, and opens again with the edit.
**AC-2**: The save keeps the picture as it was (the check for losses is unchanged).

## Tests
`src/web/tests/ui/vaultOffice.ui.spec.ts` in Chromium (fails without the fix); `src/word/tests/word.test.ts` for the pictures.
