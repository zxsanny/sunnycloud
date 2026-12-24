import type { NodeView } from '$lib/api';
import { MAX_RENDERED, OVERSCAN_LINES, type ItemWindow } from './virtualWindow';

/** One part of the photo grid: the folder tiles, or the file tiles below them. */
export interface GridPart {
  /** Items the layout reserves room for. */
  count: number;
  perLine: number;
  /** Height of one line of tiles in pixels, with the gap below it. */
  lineHeight: number;
}

export interface GridParts {
  folders: GridPart;
  files: GridPart;
  /** Pixels between the two parts, on top of the gap below the last line of folders. */
  between: number;
}

const linesOf = (part: GridPart) => Math.ceil(part.count / part.perLine);
const filesTop = ({ folders, between }: GridParts) =>
  folders.count === 0 ? 0 : linesOf(folders) * folders.lineHeight + between;

/** The grid shows the folders first; the listing mixes them with the files by name. */
export function foldersFirst(items: NodeView[]): { folders: NodeView[]; files: NodeView[] } {
  return {
    folders: items.filter((node) => node.kind === 'folder'),
    files: items.filter((node) => node.kind !== 'folder'),
  };
}

function partWindow(part: GridPart, first: number, last: number): ItemWindow {
  const lines = linesOf(part);
  const from = Math.min(lines, Math.max(0, first));
  const to = Math.min(lines, Math.max(from, last));
  return {
    start: Math.min(part.count, from * part.perLine),
    end: Math.min(part.count, to * part.perLine),
    before: from * part.lineHeight,
    after: (lines - to) * part.lineHeight,
  };
}

/**
 * `itemWindow` for the two parts together: the visible lines plus the overscan, at most `MAX_RENDERED` tiles in all.
 * The lines are counted through both parts, the folders' first.
 */
export function gridWindow(
  parts: GridParts,
  scrolled: number,
  viewport: number,
): { folders: ItemWindow; files: ItemWindow } {
  const { folders, files } = parts;
  const folderLines = linesOf(folders);
  const lines = folderLines + linesOf(files);
  const lineAt = (y: number) =>
    y < filesTop(parts)
      ? Math.min(folderLines, Math.floor(y / folders.lineHeight))
      : folderLines + Math.floor((y - filesTop(parts)) / Math.max(1, files.lineHeight));
  const visible = Math.min(lineAt(Math.max(0, scrolled)), Math.max(0, lines - 1));
  const first = Math.max(0, visible - OVERSCAN_LINES);
  const wanted = lineAt(Math.max(0, scrolled) + Math.max(0, viewport)) + 1 + OVERSCAN_LINES;
  let last = first;
  let room = MAX_RENDERED;
  while (last < Math.min(lines, wanted)) {
    room -= last < folderLines ? folders.perLine : files.perLine;
    if (room < 0) break;
    last += 1;
  }
  return {
    folders: partWindow(folders, first, last),
    files: partWindow(files, first - folderLines, last - folderLines),
  };
}

/** The top of the line that holds the item at `index` of the folders followed by the files. */
export function topOf(parts: GridParts, index: number): number {
  const { folders, files } = parts;
  if (index < folders.count) return Math.floor(index / folders.perLine) * folders.lineHeight;
  return filesTop(parts) + Math.floor((index - folders.count) / files.perLine) * files.lineHeight;
}

/**
 * How many items Down (`down`) or Up moves from `index`. Inside a part that is one line. Between the parts, whose
 * columns have other widths, it goes to the tile below or above the middle of the current one.
 */
export function lineStep(parts: GridParts, index: number, down: boolean): number {
  const { folders, files } = parts;
  const across = (column: number, from: GridPart, to: GridPart) =>
    Math.floor(((column + 0.5) / from.perLine) * to.perLine);
  const lastLine = (linesOf(folders) - 1) * folders.perLine;
  if (index < folders.count) {
    if (!down || files.count === 0) return folders.perLine;
    if (index < lastLine) return Math.min(folders.perLine, folders.count - 1 - index);
    const to = Math.min(across(index % folders.perLine, folders, files), files.count - 1);
    return folders.count + to - index;
  }
  const at = index - folders.count;
  if (down || at >= files.perLine || folders.count === 0) return files.perLine;
  return index - Math.min(lastLine + across(at, files, folders), folders.count - 1);
}
