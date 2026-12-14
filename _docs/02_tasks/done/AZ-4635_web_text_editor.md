---
loop: 1
branch: loop/1-text-editor
---
# The web app edits text files

**Task**: AZ-4635_web_text_editor
**Complexity**: 3 points
**Component**: 16 web_app
**Tracker**: AZ-4635
**Epic**: AZ-3632 (E-26)

## Problem

Opening a `.txt`, `.log` or similar file in the web app only downloads it. Owner, 2026-12-14: add basic text
editing; text types open in a text editor.

## Behaviour (AC-83)

- A click on a file whose extension is a text type opens an editor. A file the viewer already shows (image, video)
  keeps the viewer.
- Save (button, Ctrl+S or Cmd+S) stores a new revision of the same file. CRLF line endings and a UTF-8 byte-order
  mark are kept. Save is off while nothing changed.
- When the file changed elsewhere meanwhile, the save still succeeds, the other content is kept as a conflict copy
  and the editor says so.
- A file over 2 MiB, or one that is not UTF-8 text, is not opened; the dialog says why and offers the download.
- Closing with unsaved changes asks first; leaving the page asks too.
- A failed save keeps the text in the editor and can be tried again.

## Acceptance criteria

| # | Given / When / Then | Test |
|---|---------------------|------|
| AC-1 | `notes.txt` / click its name / the editor shows its text | unit, smoke |
| AC-2 | A CRLF file with a byte-order mark / edit and save / the new revision keeps both | unit |
| AC-3 | The file changed after it was opened / save / saved, conflict copy kept, notice shown | unit |
| AC-4 | 3 MiB or non-UTF-8 content / click / not editable, download offered | unit |
| AC-5 | Unsaved changes / close / asked before anything is discarded | unit |
| AC-6 | The server refuses or is unreachable / save / the text stays and the error is shown | unit |

## Excluded

HTML, SVG, XML and JavaScript files stay download-only, as AC-47 treats them as active content. Creating new files, syntax highlighting, find and replace, share-link pages, vault files, the mobile and desktop
apps. A save that would exceed 2 MiB is refused with a message. A file with mixed line endings is written with CRLF
once edited, and lone CR endings become LF.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Version history is out of scope, so a user cannot get back the text a save replaced | Owner | accepted-risk | Low |
