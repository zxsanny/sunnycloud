# Feature assessment — loop 28

loop: 28
feature: office-editors, Excel
rounds: 1
verdict: COMPLETE for `.xlsx` files on the web
report_of_round: 1

## Round 1

**Date**: 2026-12-23

Tests: X = `src/excel/src/tests.rs` and `tests/`, W = `lib/live/sheet/*.test.ts`, S = `smoke28.mjs`.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| AZ-4772 AC-1 | Several people edit cells, rows, columns and sheets at once and end with the server's workbook | covered | X (three people, random edits), S |
| AZ-4772 AC-2 | A value typed while a row comes in above lands in the row its author saw | covered | X, W, S |
| AZ-4772 AC-3 | Undo takes back only one's own last edit, or says why not | covered | X, W, S |
| AZ-4772 AC-4 | An edit that would make the file impossible to save is refused before it is confirmed | covered | X, S, random edits on 24 workbooks |
| AZ-4773 AC-1 | Sheets, cells, widths, colours, merged cells and formatted numbers are shown | covered | S, looked at in light and dark |
| AZ-4773 AC-2 | Changes of others appear without a reload | covered | W, S |
| AZ-4773 AC-3 | The engine loads only for a workbook, in a Worker, under the content policy | covered | S |
| AZ-4773 AC-4 | A large sheet scrolls without freezing | covered | S (50,000 rows; longest frame about 50 ms) |
| AZ-4774 AC-1 | Typing, deleting, copying and pasting with the keyboard | covered | W, S |
| AZ-4774 AC-2 | The formula line | covered | W, S |
| AZ-4774 AC-3 | Bold, italic, colours, number format, rows, columns and sheets | covered | W, S, the mouse walk |
| AZ-4774 AC-4 | The selections of others with their names | covered | S |
| AZ-4774 AC-5 | The reason when rows or columns cannot change | covered | X, W, S |

## Independent review

Two read-only agents read the change, one the page, one the engine and the server. They found 22 defects that the tests had
not shown: 14 in the page, mostly races that put text into the wrong cell or lost it, and 8 in the engine and the server. All are
fixed. The three serious ones of the engine: undoing a sheet's name broke formulas typed since; one undo could run for a minute
and end the engine for everybody; sparklines, formats and protected ranges stayed in their old place, unsaid, when rows moved.

## What stays as it is

- Rows and columns are refused where a table, conditional formatting, sparklines, a pivot table and the like would stay in their
  old place. The engine (BetterOffice 0.7.1) does not move them. Many real workbooks have tables, so a person will meet this.
- An undo on a very heavy workbook reaches back over about 4 seconds of the engine's work.
- Page breaks, the remembered sort order and custom views stay where they were when rows move.

### Not walked
Excel itself, Safari, Firefox and phones.
