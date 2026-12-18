---
loop: 3
branch: loop/3-drive-like-files
---
# The Files page selects and opens like a file manager

**Task**: AZ-4701_files_page_like_a_file_manager
**Complexity**: 5 points
**Component**: 16 web_app
**Tracker**: AZ-4701
**Epic**: AZ-3632 (E-26)

## Problem

Owner, 2026-12-18: "make visually work with sunnycloud similar as work with google drive: remove checkboxes, make
possible to select couple of files with simple click, double click opens file or folder. Also, when I open file or
photo or video, would be possible to go previous and next clicking on arrow buttons on the left and right, also
keyboard - left right up down keys moves the selection, shift and control behaviour would select many - similar as in
windows explorer."

Today the list view has a checkbox per row (only where the person may change files), a click on a name opens it at
once, the grid view has no selection at all, and the viewer shows one file with no way to the next.

## Behaviour

- No checkboxes. List and grid views both select by click, in the person's own folders and in shared ones; the bar
  with Move and Delete still appears only where the person may change files.
- Mouse: a click selects only that item; Ctrl+click (Cmd+click on a Mac) adds or removes one item; Shift+click selects
  everything from the last clicked item to this one (Ctrl+Shift+click adds that range). A click on the free space of
  the list clears the selection. The row's menu button does not change the selection.
- A double-click opens: a folder is entered, a text file the person may edit opens in the editor, any other file
  opens in the viewer (a file with no preview shows the existing "No preview" text and Download).
- Touch: a tap opens, as a double-click does with a mouse; a long press selects; while anything is selected a tap
  adds or removes an item.
- Keyboard, with the focus on the list: Up/Down move the selection one row in the list view and one line of tiles in
  the grid view; Left/Right move it one item; Home/End go to the first and last loaded item. Shift+arrow extends the
  selection from the last clicked item, Ctrl+arrow moves only the focus, Ctrl+Space adds or removes the focused item,
  Space selects it, Enter opens it, Escape clears the selection. The focused item is scrolled into view; going past
  the last loaded item loads the next page.
- Viewer: arrow buttons on its left and right edges show the previous and next file of the folder, in listing order,
  skipping folders and files that open in the editor; the Left and Right keys do the same unless a video has the focus.
  A button is off at the first and last loaded file, and nearing the last loaded file loads the next page. Closing the
  viewer leaves the last shown file selected.

## Acceptance criteria

| # | Given / When / Then | Test |
|---|---------------------|------|
| AC-1 | A folder listing / click a, then Ctrl+click c / a and c are selected, no checkbox on the page | unit |
| AC-2 | a selected / Shift+click d / a to d are selected | unit |
| AC-3 | A folder or photo row / double-click / the folder opens or the viewer shows the photo | unit |
| AC-4 | The focus on the list, b selected / Down, Shift+Down / c, then c and d selected (grid: Down moves by a line) | unit |
| AC-5 | The viewer shows the 2nd of 3 photos / Right key, then the left arrow button twice / 3rd, 2nd, 1st shown; at the 1st the left button is off | unit |
| AC-6 | A read-only shared folder / click a row / the row is selected and no Move or Delete appears | unit |

## Excluded

Select all (Ctrl+A) and the Delete key: the listing is paged and the project has no "select all" without a server-side
operation (description section "Large listings"). Drag to move, a rubber-band selection, the "Shared with me" page and
the public share page keep their behaviour. Opening a folder in a new tab by middle click is lost with the name link.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| A tap opens on touch screens, so selection there needs a long press, which is less obvious | Owner request (Drive behaviour) | accepted-risk | Low |
