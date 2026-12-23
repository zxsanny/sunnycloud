import type { YrsLoc, YrsSession, YrsStoryRange } from '@betteroffice/docx/yrs';

/** Stands for a picture, a break or another thing in a line that is one step for the cursor. */
const THING = '\uFFFC';

/** A paragraph as the cursor walks through it: one character for every step of an offset. */
export function lineOf(session: YrsSession, { story, paraId }: YrsLoc): string {
  let line = '';
  for (const part of session.paragraphSegments(story, paraId) ?? []) {
    if (part.kind === 'text') line += part.text;
    else if (part.kind === 'embed') line += THING;
  }
  return line;
}

const characters = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
const words = new Intl.Segmenter(undefined, { granularity: 'word' });

export type Step = 'character' | 'word';

/** The next place for a cursor in a line; null when the line ends there. */
export function step(line: string, from: number, way: -1 | 1, by: Step): number | null {
  if (way < 0 ? from <= 0 : from >= line.length) return null;
  if (by === 'character') {
    const part = characters.segment(line).containing(way < 0 ? from - 1 : from);
    if (!part) return null;
    return way < 0 ? part.index : part.index + part.segment.length;
  }
  if (way < 0) {
    const before = [...words.segment(line.slice(0, from))];
    // Back over the space to the start of the word before it.
    return before.findLast((part) => part.segment.trim() !== '')?.index ?? 0;
  }
  const parts = [...words.segment(line)];
  return (
    parts.find((part) => part.index > from && part.segment.trim() !== '')?.index ?? line.length
  );
}

/** The word around a place, for a double click. */
export function wordAt(line: string, at: number): [from: number, to: number] {
  const part = words.segment(line).containing(Math.min(at, Math.max(0, line.length - 1)));
  return part ? [part.index, part.index + part.segment.length] : [at, at];
}

/** What a Word file can hold of a text (XML 1.0), with one kind of line end. */
export const clean = (text: string) =>
  text
    .replace(/\r\n?|[\u2028\u2029]/g, '\n')
    // eslint-disable-next-line no-control-regex -- these are the ones to leave out
    .replace(/[\0-\x08\x0b\x0c\x0e-\x1f\uFFFE\uFFFF]/g, '')
    .toWellFormed();

export const samePlace = (a: YrsLoc, b: YrsLoc) =>
  a.story === b.story && a.paraId === b.paraId && a.offset === b.offset;

/** From the first to the last of two places in one story. */
export function rangeOf(session: YrsSession, a: YrsLoc, b: YrsLoc): YrsStoryRange {
  let [start, end] = [a, b];
  if (a.paraId === b.paraId) {
    if (a.offset > b.offset) [start, end] = [b, a];
  } else {
    const first = session
      .paragraphSpans(a.story)
      .find(({ paraId }) => paraId === a.paraId || paraId === b.paraId);
    if (first?.paraId === b.paraId) [start, end] = [b, a];
  }
  return {
    story: a.story,
    start: { paraId: start.paraId, offset: start.offset },
    end: { paraId: end.paraId, offset: end.offset },
  };
}

export const startOf = ({ story, start }: YrsStoryRange): YrsLoc => ({ story, ...start });
export const endOf = ({ story, end }: YrsStoryRange): YrsLoc => ({ story, ...end });
