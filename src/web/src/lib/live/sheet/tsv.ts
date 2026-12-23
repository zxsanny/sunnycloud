/** Cells as text between programs: tabs between them, a line for each row, quotes around cells that hold either. */
export const toText = (rows: string[][]) =>
  rows
    .map((row) =>
      row
        .map((cell) => (/["\t\n\r]/.test(cell) ? `"${cell.replaceAll('"', '""')}"` : cell))
        .join('\t'),
    )
    .join('\n');

export function fromText(text: string): string[][] {
  const rows: string[][] = [];
  // A quoted cell ends before a tab, a new line or the end; any other quote is a character of its cell.
  const cells = /(?:"((?:[^"]|"")*)"(?=[\t\r\n]|$)|([^\t\r\n]*))(\t|\r\n|\n|\r|$)/gy;
  let row: string[] = [];
  for (const [whole, quoted, plain, end] of text.matchAll(cells)) {
    // The empty match after a last line that ended.
    if (whole === '' && row.length === 0 && rows.length > 0) break;
    row.push(quoted?.replaceAll('""', '"') ?? plain ?? '');
    if (end === '\t') continue;
    rows.push(row);
    row = [];
    if (end === '') break;
  }
  return rows;
}
