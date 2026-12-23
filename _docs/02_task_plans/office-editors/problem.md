---
loop: 23
branch: loop/23-office-editors
---
# Editing documents, spreadsheets and text in the web app

Owner, 2026-12-23: "We need basic simple editor for xlsx and docx. Also for txt and other text formats. For docx we can
reuse the same text editor with bigger functionality (cause format allows that). Make a proper research for that, reuse
existing free tools. If none available appropriate (which we could easily extend and it would be possibly to properly
customise to have visually appealing), then form tasks to write our own".

Today a double click on a `.docx` or `.xlsx` shows "No preview" with a download. Text files open in a plain text box
(AC-83, loop 1) with no search, line numbers or colouring.

## Code sections / UI locations for this loop

The owner named the editor that opens from the Files page ("the same text editor"), that is the dialog loop 1 built.
It also opens from "Shared with me".

## Expected input and output

| Input | Expected |
|-------|----------|
| Double click `contract.docx` | The document with its pages and formatting; a toolbar; Save stores a new revision |
| Double click `budget.xlsx` | The sheets, a formula line, a toolbar; changing a cell recalculates; Save stores a new revision |
| Edit one word or cell in a file with a chart, comments and a picture | All of them are still in the saved file |
| Double click `notes.md` | The text with line numbers, colouring and search |
| A damaged file, or one with a password | Not opened; the dialog says why and offers the download |

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| A save overwrites a person's document and there is no version history for them (the operator can restore a replaced file within the retention period) | Untouched content must survive a save, tested on real files; owner | open | High |
| Both engines come from young projects led by one main developer each | Exact versions pinned, engine behind one small interface; owner | open | Medium |
| A crafted file is parsed in the signed-in page | CSP, size limits, no macros run; next security step | open | Medium |
