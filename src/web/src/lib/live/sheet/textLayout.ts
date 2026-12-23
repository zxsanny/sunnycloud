/** How text is broken and placed: the rules of the engine's `wrap.rs` and `number_format.rs`. */

type Measure = (text: string) => number;
type Align = 'left' | 'center' | 'right';
type Line = readonly [from: number, to: number];

export interface NumberLayout {
  left: number;
  width: number;
  /** `offset` counts bytes of UTF-8. */
  parts: { offset: number; kind: 'padding' | 'fill'; character: string }[];
  /** The number, when it may be shown with fewer digits. */
  general?: number;
  overflow?: boolean;
}

const letters = new Intl.Segmenter(undefined, { granularity: 'grapheme' });

/** The lines of a wrapped cell: at line ends, then at spaces, and inside a word that is wider than the cell. */
export function wrapLines(
  text: string,
  width: number,
  measure: (from: number, to: number) => number,
  /** No more than these are shown. */
  most = Infinity,
): Line[] {
  const lines: Line[] = [];
  let at = 0;
  const paragraphs = text.replace(/\r?\n$/, '').split('\n');
  paragraphs.forEach((raw, index) => {
    if (lines.length >= most) return;
    const end = at + raw.replace(/\r$/, '').length;
    wrapParagraph(text, at, end, width, measure, lines, most);
    const last = lines.at(-1);
    if (last && index < paragraphs.length - 1) {
      const trimmed = text.slice(last[0], last[1]).replace(/ +$/, '');
      lines[lines.length - 1] = [last[0], last[0] + trimmed.length];
    }
    at += raw.length + 1;
  });
  return lines;
}

function wrapParagraph(
  text: string,
  from: number,
  to: number,
  width: number,
  measure: (from: number, to: number) => number,
  lines: Line[],
  most: number,
) {
  if (lines.length >= most) return;
  if (measure(from, to) <= width) {
    lines.push([from, to]);
    return;
  }
  let start = from;
  let end: number | null = null;
  for (const word of text.slice(from, to).matchAll(/[^ ]+/g)) {
    const wordStart = from + word.index;
    const wordEnd = wordStart + word[0].length;
    if (end !== null) {
      if (measure(start, wordEnd) <= width) {
        end = wordEnd;
        continue;
      }
      lines.push([start, end]);
      start = wordStart;
    }
    end = wordEnd;
    if (measure(start, wordEnd) <= width) continue;
    let taken = start;
    for (const { index, segment } of letters.segment(text.slice(start, wordEnd))) {
      const next = start + index + segment.length;
      if (taken > start && measure(start, next) > width) {
        lines.push([start, taken]);
        return wrapParagraph(text, taken, to, width, measure, lines, most);
      }
      taken = next;
    }
  }
  lines.push([start, to]);
}

/** How many lines from the baseline of a cell with one line, by where its text stands. */
export const lineOffset = (index: number, count: number, valign: 'top' | 'center' | 'bottom') =>
  ({ top: index, center: index - (count - 1) / 2, bottom: index - (count - 1) })[valign];

/** A number with as many digits as fit; null when none do. */
export function fitGeneral(value: number, width: number, measure: Measure): string | null {
  for (let digits = 11; digits > 0; digits -= 1) {
    const shown = String(Number(value.toPrecision(digits))).replace('e', 'E');
    if (measure(shown) <= width) return shown;
    // Fewer digits before the point would be another number.
    if (!shown.includes('.') && !shown.includes('E')) return null;
  }
  return null;
}

/** Text with gaps as wide as a character (`_`) or up to the edge (`*`), or `####` when a number does not fit. */
export function layoutParts(
  text: string,
  layout: NumberLayout,
  align: Align,
  measure: Measure,
  fit: (value: number, width: number) => string | null,
): { text: string; x: number }[] {
  const { left, width, general, overflow } = layout;
  const placed = (wide: number) =>
    left + { left: 0, center: (width - wide) / 2, right: width - wide }[align];
  const bytes = new TextEncoder().encode(text);
  const plain = bytes.length === text.length;
  const place = (offset: number) =>
    plain ? offset : new TextDecoder().decode(bytes.subarray(0, offset)).length;

  const parts = layout.parts.map((part) => ({ ...part, at: place(part.offset) }));
  let cursor = 0;
  let fixed = 0;
  for (const { at, kind, character } of parts) {
    fixed += measure(text.slice(cursor, at));
    if (kind === 'padding') fixed += measure(character);
    cursor = kind === 'padding' ? at + 1 : at;
  }
  fixed += measure(text.slice(cursor));
  if (overflow && fixed > width) {
    const short = general === undefined ? null : fit(general, width);
    const shown = short ?? '#'.repeat(Math.max(1, Math.floor(width / measure('#'))));
    return [{ text: shown, x: placed(measure(shown)) }];
  }

  const fills = parts.some(({ kind }) => kind === 'fill');
  const extra = fills ? Math.max(0, width - fixed) : 0;
  const pieces: { text: string; x: number }[] = [];
  let x = placed(fixed + extra);
  const add = (piece: string) => {
    if (piece !== '') pieces.push({ text: piece, x });
    x += measure(piece);
  };
  cursor = 0;
  for (const { at, kind, character } of parts) {
    add(text.slice(cursor, at));
    const advance = measure(character);
    if (kind === 'padding') {
      x += advance;
      cursor = at + 1;
    } else {
      const count = advance > 0 ? Math.floor(extra / advance) : 0;
      if (count > 0) pieces.push({ text: character.repeat(count), x });
      x += extra;
      cursor = at;
    }
  }
  add(text.slice(cursor));
  return pieces;
}
