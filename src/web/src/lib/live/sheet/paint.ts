import type { Area } from './protocol';
import { fitGeneral, layoutParts, lineOffset, wrapLines, type NumberLayout } from './textLayout';

/** The engine's drawing list (`betteroffice-xlsx-render`, `display_list.rs`), in pixels of the view. */
export interface Frame {
  list: { commands: Command[]; grid: Grid };
  /** How far the sheet scrolls. */
  width: number;
  height: number;
}

export interface Grid {
  startRow: number;
  startCol: number;
  dividerX?: number;
  dividerY?: number;
  /** Which rows and columns are seen, when not one after the other. */
  rowIndices?: number[];
  colIndices?: number[];
  /** Where each begins, and the end of the last. */
  rowOffsets: number[];
  colOffsets: number[];
  rowSizes?: number[];
  colSizes?: number[];
}

interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

type PathStep =
  | { type: 'move' | 'line'; x: number; y: number }
  | { type: 'quad'; cpx: number; cpy: number; x: number; y: number }
  | {
      type: 'cubic';
      cp1x: number;
      cp1y: number;
      cp2x: number;
      cp2y: number;
      x: number;
      y: number;
    }
  | { type: 'close' };

interface Font {
  fontFamily?: string;
  fontSize: number;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  underlineStyle?: string;
  strike?: boolean;
  color: string;
}

export interface TextCommand extends Font {
  op: 'text';
  x: number;
  y: number;
  text: string;
  clip: Rect;
  align: 'left' | 'center' | 'right';
  dashedUnderline?: boolean;
  highlight?: string;
  numberFormat?: NumberLayout;
  rotationDeg?: number;
  rotationBox?: Rect;
  rotationValign?: 'top' | 'center' | 'bottom';
  stacked?: boolean;
  wrap?: {
    width: number;
    lineHeight: number;
    valign: 'top' | 'center' | 'bottom';
    maxLines?: number;
  };
  runs?: (Partial<Font> & {
    start: number;
    end: number;
    baseline?: 'superscript' | 'subscript';
  })[];
}

export type Command =
  | (Rect & { op: 'fillRect'; color: string; clip?: Rect })
  | (Rect & {
      op: 'patternFill';
      pattern: string;
      fg: string;
      bg: string;
      originX: number;
      originY: number;
      clip?: Rect;
    })
  | {
      op: 'line';
      x1: number;
      y1: number;
      x2: number;
      y2: number;
      width: number;
      color: string;
      style?: 'dashed' | 'dotted' | 'double';
      clip?: Rect;
    }
  | {
      op: 'path';
      commands: PathStep[];
      fill: string;
      stroke?: { color: string; width: number };
      clip?: Rect;
    }
  | (Rect & {
      op: 'image';
      assetId: string;
      crop?: { left?: number; top?: number; right?: number; bottom?: number };
      clip?: Rect;
    })
  | TextCommand;

export interface Palette {
  /** A colour of the file as it is on this page. */
  file: (colour: string) => string;
  paper: string;
  gridline: string;
}

/** What the engine gives the lines between cells. */
const GRIDLINE = '#d4d4d4';
const PX_PER_POINT = 96 / 72;
/** How far apart the lines of a pattern are, and how thick, by the names of the file format. */
const HATCH: Record<string, { gap: number; thick: number; ways: ('-' | '|' | '/' | '\\')[] }> = {
  darkHorizontal: { gap: 4, thick: 2, ways: ['-'] },
  darkVertical: { gap: 4, thick: 2, ways: ['|'] },
  darkDown: { gap: 4, thick: 2, ways: ['\\'] },
  darkUp: { gap: 4, thick: 2, ways: ['/'] },
  darkGrid: { gap: 4, thick: 2, ways: ['-', '|'] },
  darkTrellis: { gap: 4, thick: 2, ways: ['/', '\\'] },
  lightHorizontal: { gap: 4, thick: 1, ways: ['-'] },
  lightVertical: { gap: 4, thick: 1, ways: ['|'] },
  lightDown: { gap: 4, thick: 1, ways: ['\\'] },
  lightUp: { gap: 4, thick: 1, ways: ['/'] },
  lightGrid: { gap: 4, thick: 1, ways: ['-', '|'] },
  lightTrellis: { gap: 4, thick: 1, ways: ['/', '\\'] },
};
/** How much of a dotted pattern is its first colour. */
const SHADE: Record<string, number> = {
  darkGray: 0.75,
  mediumGray: 0.5,
  lightGray: 0.25,
  gray125: 0.125,
  gray0625: 0.0625,
};

type Context = CanvasRenderingContext2D;

const fontOf = ({ fontFamily, fontSize, bold, italic }: Font) => {
  const family = fontFamily ? `"${fontFamily.replace(/["\\\n]/g, '')}", ` : '';
  const style = `${italic ? 'italic ' : ''}${bold ? 'bold ' : ''}`;
  return `${style}${fontSize * PX_PER_POINT}px ${family}Carlito, 'Sheet Sans', sans-serif`;
};

/** Draws the cells of one frame. `picture` answers null while it is not there yet. */
export function paintCells(
  ctx: Context,
  commands: Command[],
  palette: Palette,
  picture: (id: string) => CanvasImageSource | null,
) {
  for (const command of commands) {
    ctx.save();
    if (command.clip) {
      const { x, y, w, h } = command.clip;
      ctx.beginPath();
      ctx.rect(x, y, w, h);
      ctx.clip();
    }
    switch (command.op) {
      case 'fillRect':
        ctx.fillStyle = palette.file(command.color);
        ctx.fillRect(command.x, command.y, command.w, command.h);
        break;
      case 'patternFill':
        paintPattern(ctx, command, palette);
        break;
      case 'line':
        paintLine(ctx, command, palette);
        break;
      case 'path':
        paintPath(ctx, command, palette);
        break;
      case 'image': {
        const image = picture(command.assetId);
        if (image) paintImage(ctx, command, image as ImageBitmap);
        break;
      }
      case 'text':
        paintText(ctx, command, palette);
        break;
    }
    ctx.restore();
  }
}

function paintPattern(
  ctx: Context,
  command: Extract<Command, { op: 'patternFill' }>,
  palette: Palette,
) {
  const { x, y, w, h, pattern, originX, originY } = command;
  ctx.beginPath();
  ctx.rect(x, y, w, h);
  ctx.clip();
  ctx.fillStyle = palette.file(command.bg);
  ctx.fillRect(x, y, w, h);
  ctx.fillStyle = ctx.strokeStyle = palette.file(command.fg);
  const hatch = HATCH[pattern];
  if (!hatch) {
    ctx.globalAlpha = SHADE[pattern] ?? 1;
    ctx.fillRect(x, y, w, h);
    return;
  }
  const { gap, thick, ways } = hatch;
  const first = (from: number, origin: number) => origin + Math.floor((from - origin) / gap) * gap;
  ctx.lineWidth = thick;
  ctx.beginPath();
  for (const way of ways) {
    if (way === '-') {
      for (let at = first(y, originY); at <= y + h; at += gap) ctx.rect(x, at, w, thick);
    } else if (way === '|') {
      for (let at = first(x, originX); at <= x + w; at += gap) ctx.rect(at, y, thick, h);
    }
  }
  ctx.fill();
  ctx.beginPath();
  for (const way of ways) {
    if (way !== '/' && way !== '\\') continue;
    for (let at = first(x - h, originX); at <= x + w + h; at += gap) {
      ctx.moveTo(at, way === '/' ? y + h : y);
      ctx.lineTo(at + h, way === '/' ? y : y + h);
    }
  }
  ctx.stroke();
}

function paintLine(ctx: Context, command: Extract<Command, { op: 'line' }>, palette: Palette) {
  const { x1, y1, x2, y2, width, style } = command;
  const colour = command.color === GRIDLINE ? palette.gridline : palette.file(command.color);
  ctx.fillStyle = ctx.strokeStyle = colour;
  const across = y1 === y2;
  if (style === undefined && (across || x1 === x2)) {
    // On whole pixels, or a thin line is a blur over two.
    const half = Math.floor(width / 2);
    if (across) ctx.fillRect(Math.min(x1, x2), Math.round(y1) - half, Math.abs(x2 - x1), width);
    else ctx.fillRect(Math.round(x1) - half, Math.min(y1, y2), width, Math.abs(y2 - y1));
    return;
  }
  if (style === 'double') {
    const rail = Math.max(1, width / 3);
    const off = (width - rail) / 2;
    ctx.lineWidth = rail;
    for (const side of [-off, off]) {
      ctx.beginPath();
      ctx.moveTo(x1 + (across ? 0 : side), y1 + (across ? side : 0));
      ctx.lineTo(x2 + (across ? 0 : side), y2 + (across ? side : 0));
      ctx.stroke();
    }
    return;
  }
  if (style === 'dashed') ctx.setLineDash([width * 3 + 1, width * 2]);
  if (style === 'dotted') ctx.setLineDash([width, width]);
  ctx.lineWidth = width;
  ctx.beginPath();
  ctx.moveTo(x1, y1);
  ctx.lineTo(x2, y2);
  ctx.stroke();
}

function paintPath(ctx: Context, command: Extract<Command, { op: 'path' }>, palette: Palette) {
  ctx.beginPath();
  for (const step of command.commands) {
    if (step.type === 'move') ctx.moveTo(step.x, step.y);
    else if (step.type === 'line') ctx.lineTo(step.x, step.y);
    else if (step.type === 'quad') ctx.quadraticCurveTo(step.cpx, step.cpy, step.x, step.y);
    else if (step.type === 'cubic') {
      ctx.bezierCurveTo(step.cp1x, step.cp1y, step.cp2x, step.cp2y, step.x, step.y);
    } else ctx.closePath();
  }
  ctx.fillStyle = palette.file(command.fill);
  ctx.fill();
  if (!command.stroke) return;
  ctx.strokeStyle = palette.file(command.stroke.color);
  ctx.lineWidth = command.stroke.width;
  ctx.stroke();
}

function paintImage(
  ctx: Context,
  { x, y, w, h, crop = {} }: Extract<Command, { op: 'image' }>,
  image: ImageBitmap,
) {
  const { left = 0, top = 0, right = 0, bottom = 0 } = crop;
  const { width, height } = image;
  const across = width * (1 - left - right);
  const down = height * (1 - top - bottom);
  if (across > 0 && down > 0) {
    ctx.drawImage(image, width * left, height * top, across, down, x, y, w, h);
  }
}

/** A piece of a line in one font. */
interface Piece {
  text: string;
  font: Font;
  shift: number;
}

/** The text from `start` to `end` in the fonts of its runs. */
function piecesOf(command: TextCommand, start: number, end: number): Piece[] {
  const pieces: Piece[] = [];
  const add = (from: number, to: number, font: Font, shift = 0) => {
    if (to > from) pieces.push({ text: command.text.slice(from, to), font, shift });
  };
  let at = start;
  for (const run of command.runs ?? []) {
    const from = Math.max(run.start, at);
    const to = Math.min(run.end, end);
    if (to <= from) continue;
    add(at, from, command);
    const font = { ...command, ...run };
    const { fontSize } = font;
    // Small letters above or below the line are as in other programs: two thirds, a third up or a sixth down.
    if (run.baseline) font.fontSize = fontSize * 0.66;
    const shift = run.baseline ? { superscript: -0.33, subscript: 0.16 }[run.baseline] : 0;
    add(from, to, font, shift * fontSize * PX_PER_POINT);
    at = to;
  }
  add(at, end, command);
  return pieces;
}

function paintText(ctx: Context, command: TextCommand, palette: Palette) {
  const { text, align, x, y, wrap } = command;
  const measure = (part: string) => ctx.measureText(part).width;
  ctx.textBaseline = 'alphabetic';
  ctx.font = fontOf(command);
  if (command.stacked) return paintStacked(ctx, command, palette);
  if (command.rotationDeg) return paintTurned(ctx, command, palette);

  if (command.numberFormat) {
    const { numberFormat } = command;
    const parts = layoutParts(text, numberFormat, align, measure, (value, width) =>
      fitGeneral(value, width, measure),
    );
    for (const part of parts) paintPieces(ctx, pieceOf(command, part.text), part.x, y, palette);
    return;
  }
  const width = (from: number, to: number) => {
    if (!command.runs?.length) return measure(text.slice(from, to));
    const pieces = piecesOf(command, from, to);
    return widthOf(ctx, pieces);
  };
  const lines = wrap
    ? wrapLines(text, wrap.width, width, wrap.maxLines)
    : [[0, text.length] as const];
  const kept = lines.slice(0, wrap?.maxLines);
  kept.forEach(([from, to], index) => {
    const pieces = piecesOf(command, from, to);
    const wide = align === 'left' ? 0 : widthOf(ctx, pieces);
    const left = x - (align === 'right' ? wide : align === 'center' ? wide / 2 : 0);
    const down = wrap ? wrap.lineHeight * lineOffset(index, kept.length, wrap.valign) : 0;
    paintPieces(ctx, pieces, left, y + down, palette);
  });
}

const pieceOf = (font: TextCommand, text: string): Piece[] => [{ text, font, shift: 0 }];

function widthOf(ctx: Context, pieces: Piece[]): number {
  let width = 0;
  for (const { text, font } of pieces) {
    ctx.font = fontOf(font);
    width += ctx.measureText(text).width;
  }
  return width;
}

function paintPieces(ctx: Context, pieces: Piece[], x: number, y: number, palette: Palette) {
  let at = x;
  for (const { text, font, shift } of pieces) {
    ctx.font = fontOf(font);
    ctx.fillStyle = palette.file(font.color);
    const { width } = ctx.measureText(text);
    ctx.fillText(text, at, y + shift);
    const size = font.fontSize * PX_PER_POINT;
    const thick = Math.max(1, Math.round(size / 14));
    const under = Math.round(y + shift + size * 0.12);
    if (font.underline) {
      ctx.fillRect(at, under, width, thick);
      if (/double/i.test(font.underlineStyle ?? '')) {
        ctx.fillRect(at, under + thick * 2, width, thick);
      }
    }
    if (font.strike) ctx.fillRect(at, Math.round(y + shift - size * 0.28), width, thick);
    at += width;
  }
}

/** Letters one below the other. */
function paintStacked(ctx: Context, command: TextCommand, palette: Palette) {
  const box = command.rotationBox ?? command.clip;
  const letters = [...command.text];
  const step = command.fontSize * PX_PER_POINT * 1.2;
  const spare = box.h - step * letters.length;
  const top = { top: 0, center: spare / 2, bottom: spare }[command.rotationValign ?? 'bottom'];
  ctx.textAlign = 'center';
  ctx.fillStyle = palette.file(command.color);
  letters.forEach((letter, index) => {
    ctx.fillText(letter, box.x + box.w / 2, box.y + top + step * (index + 0.8));
  });
}

function paintTurned(ctx: Context, command: TextCommand, palette: Palette) {
  const { rotationDeg = 0, rotationBox: box, align, rotationValign = 'bottom' } = command;
  const turn = (-rotationDeg * Math.PI) / 180;
  const size = command.fontSize * PX_PER_POINT;
  ctx.fillStyle = palette.file(command.color);
  if (!box) {
    ctx.translate(command.x, command.y);
    ctx.rotate(turn);
    ctx.textAlign = align;
    ctx.fillText(command.text, 0, 0);
    return;
  }
  const [cos, sin] = [Math.abs(Math.cos(turn)), Math.abs(Math.sin(turn))];
  const long = ctx.measureText(command.text).width;
  const line = size * 1.2;
  const wide = long * cos + line * sin;
  const high = long * sin + line * cos;
  const left = { left: 0, center: (box.w - wide) / 2, right: box.w - wide }[align];
  const top = { top: 0, center: (box.h - high) / 2, bottom: box.h - high }[rotationValign];
  ctx.translate(box.x + left + wide / 2, box.y + top + high / 2);
  ctx.rotate(turn);
  ctx.textAlign = 'center';
  ctx.fillText(command.text, 0, size * 0.33);
}

/** From where to where cells `from` to `to` are seen, or null. */
function span(offsets: number[], indices: number[], from: number, to: number) {
  const first = indices.findIndex((index) => index >= from && index <= to);
  const last = indices.findLastIndex((index) => index >= from && index <= to);
  const [start, end] = [offsets[first], offsets[last + 1]];
  return start === undefined || end === undefined ? null : ([start, end] as const);
}

const run = (start: number, count: number) => Array.from({ length: count }, (_, i) => start + i);
export const rowsOf = (grid: Grid) =>
  grid.rowIndices ?? run(grid.startRow, grid.rowOffsets.length - 1);
export const colsOf = (grid: Grid) =>
  grid.colIndices ?? run(grid.startCol, grid.colOffsets.length - 1);

/** The seen part of an area. */
export function rectOf(grid: Grid, area: Area): Rect | null {
  const down = span(grid.rowOffsets, rowsOf(grid), area.row, area.toRow);
  const across = span(grid.colOffsets, colsOf(grid), area.col, area.toCol);
  if (!down || !across) return null;
  return { x: across[0], y: down[0], w: across[1] - across[0], h: down[1] - down[0] };
}

/** The row or column at a place of the view, the nearest one for a place outside. */
export function lineAt(offsets: number[], indices: number[], at: number): number {
  let index = offsets.findIndex((offset) => offset > at) - 1;
  if (index === -2) index = indices.length - 1;
  return indices[Math.min(Math.max(index, 0), indices.length - 1)] ?? 0;
}
