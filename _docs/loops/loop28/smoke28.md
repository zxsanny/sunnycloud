# Loop 28 smoke — several people edit Excel workbooks (AZ-4771 to AZ-4774)

LOCAL_URL: http://localhost:18840 (an acceptance stack of its own: `ACC_NAME=sunnycloud-xl`, own data, target and ports; removed after the walk)
Branch: claude/excel-editor-b5025a

Two people of the mock sign-in, Chromium, the real server and the real Office process; one page light, one dark. Script:
`_docs/loops/loop28/smoke28.mjs`

## Agent walk (2026-12-23, 26/26 PASS)

- [x] The engine loads only when a workbook is opened, in a Worker, under the site's content policy
- [x] A file that is no workbook is refused with the reason
- [x] A double click shows sheets, cells, colours, merged cells, numbers, charts and pictures
- [x] Both type at once and see one workbook; each sees the other's selection with the name
- [x] A value typed while a row is put in above lands in the row its author saw; formulas follow
- [x] Undo takes back only one's own last edit, redo brings it again; Delete empties
- [x] A copied formula moves along; a table from another program is pasted cell by cell
- [x] The formula line, bold, fill, number format, new sheet and its name reach the other
- [x] What is typed offline arrives when the connection is back
- [x] The API is killed before a save: nothing confirmed is lost
- [x] The chart nobody touched is still in the saved file
- [x] A person set to "may only view" sees changes and makes none
- [x] Closing in the middle of a word keeps the word
- [x] A change that would leave a table behind is refused with the reason
- [x] A sheet of 50,000 rows by 20 columns scrolls without freezing (longest frame about 50 ms)
- [x] No conflict copy, no error on a page, the content policy held

Also looked at: 15 sample workbooks opened in the page (light or dark), the mouse (dragging, whole rows and columns, sizes, the menu),
and 125 random edits on each of 24 workbooks against the Office process, each result saved, compared and opened again.

Not checked: Excel itself (the files were read back by our engine and looked at as XML), Safari, Firefox, a phone, and
Caddy in front of the server (the route is the one of loop 23).
