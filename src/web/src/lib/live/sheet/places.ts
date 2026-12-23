import type { Area } from './protocol';

export const ROWS = 1_048_576;
export const COLS = 16_384;

/** `0` is A, `26` is AA. */
export function columnName(col: number): string {
  let name = '';
  for (let left = col + 1; left > 0; left = Math.floor((left - 1) / 26)) {
    name = String.fromCharCode(65 + ((left - 1) % 26)) + name;
  }
  return name;
}

export const cellName = (row: number, col: number) => `${columnName(col)}${row + 1}`;

export function areaName({ row, col, toRow, toCol }: Area): string {
  if (row === toRow && col === toCol) return cellName(row, col);
  if (row === 0 && toRow === ROWS - 1) return `${columnName(col)}:${columnName(toCol)}`;
  if (col === 0 && toCol === COLS - 1) return `${row + 1}:${toRow + 1}`;
  return `${cellName(row, col)}:${cellName(toRow, toCol)}`;
}

/** From one corner to the other. */
export const areaOf = (row: number, col: number, toRow: number, toCol: number): Area => ({
  row: Math.min(row, toRow),
  col: Math.min(col, toCol),
  toRow: Math.max(row, toRow),
  toCol: Math.max(col, toCol),
});

/** What another person's page sent as its selection; null for anything that is not one. */
export function readSelection(bytes: Uint8Array): { sheet: number; area: Area } | null {
  let said: unknown;
  try {
    said = JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    return null;
  }
  if (!Array.isArray(said) || said.length !== 5) return null;
  const [sheet, row, col, toRow, toCol] = said as unknown[];
  const within = (value: unknown, most: number): value is number =>
    Number.isInteger(value) && (value as number) >= 0 && (value as number) < most;
  if (!within(sheet, 65_536) || !within(row, ROWS) || !within(toRow, ROWS)) return null;
  if (!within(col, COLS) || !within(toCol, COLS)) return null;
  return { sheet, area: areaOf(row, col, toRow, toCol) };
}

export const writeSelection = (sheet: number, { row, col, toRow, toCol }: Area) =>
  new TextEncoder().encode(JSON.stringify([sheet, row, col, toRow, toCol]));
