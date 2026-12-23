// A Word document as shared state, and back. The engine is `@betteroffice/docx`; the state is a Yrs document that the
// server merges without knowing what is in it.

import { createYrsSession, saveYrsDocx, type YrsSession } from '@betteroffice/docx/yrs';
import { unzipSync, zipSync } from 'fflate';

import { difference, read, type Content } from './content.ts';
import {
  withBreaks,
  withoutPageNotes,
  withPictures,
  withSettings,
  withUntouched,
} from './repair.ts';
import { lostParts, type Edited, type Parts } from './untouched.ts';

/** The author of the state a room starts with. */
const SERVER = 1;

/** Bytes of a document with all its parts unpacked. */
const MOST_UNPACKED = 256 << 20;

/** What XML 1.0 has no way to write. */
const FORBIDDEN = /[\0-\x08\x0b\x0c\x0e-\x1f\ufffe\uffff]/;

const decoder = new TextDecoder();

/** The document cannot be edited here, or not in this way. Nothing was written. */
export class Refused extends Error {}

/** No Word document, or one above the limits. */
export class Unreadable extends Error {}

/** The shared state of a document that was not edited yet. Refuses one whose edits could not be saved. */
export async function open(original: Uint8Array): Promise<Uint8Array> {
  const source = unpacked(original);
  const session = await start(original, true);
  try {
    const state = session.encodeState();
    const first = firstParagraph(session);
    session.insertText({ ...first, offset: 0 }, 'x');
    await write(session, original, source);
    return state;
  } finally {
    session.destroy();
  }
}

/** The document with every edit in `state`. */
export async function save(original: Uint8Array, state: Uint8Array): Promise<Uint8Array> {
  const source = unpacked(original);
  const session = await start(original, false);
  try {
    try {
      session.loadState(state);
    } catch (error) {
      throw new Refused(`the state cannot be read: ${reason(error)}`);
    }
    return await write(session, original, source);
  } finally {
    session.destroy();
  }
}

/** A copy of the document that has no content yet: that comes with a state. */
export const follow = (original: Uint8Array): Promise<YrsSession> => start(original, false);

/** The parts of a document. The sizes it names are the most each part is given, so they are added up first. */
function unpacked(document: Uint8Array): Parts {
  let size = 0;
  let parts: Parts;
  try {
    parts = unzipSync(document, {
      filter: ({ originalSize }) => {
        size += originalSize;
        if (size > MOST_UNPACKED) throw new Error('too large');
        return true;
      },
    });
  } catch (error) {
    throw new Unreadable(`not a package of parts: ${reason(error)}`);
  }
  // The engine does not see it, so people would not either, and their edits would delete it.
  const hidden = Object.keys(parts).find(
    (name) => /^word\/.*\.xml$/.test(name) && decoder.decode(parts[name]).includes('<![CDATA['),
  );
  if (hidden) throw new Refused(`text the engine does not read in ${hidden}`);
  return parts;
}

async function start(original: Uint8Array, seed: boolean): Promise<YrsSession> {
  const session = await createYrsSession({ clientId: SERVER });
  try {
    session.openDocx(original, seed);
    return session;
  } catch (error) {
    session.destroy();
    throw new Unreadable(`not a document the engine reads: ${reason(error)}`);
  }
}

function firstParagraph(session: YrsSession): { story: string; paraId: string } {
  for (const story of ['body', ...session.storyIds().filter((id) => id.startsWith('body:'))]) {
    const paragraph = session.paragraphs(story)[0];
    if (paragraph) return { story, paraId: paragraph.paraId };
  }
  throw new Refused('the document has no paragraph');
}

async function write(
  session: YrsSession,
  original: Uint8Array,
  source: Parts,
): Promise<Uint8Array> {
  const before = await contentOf(original);
  const live = read(session);
  const table = changedTable(before, live);
  if (table) throw new Refused(`a table was changed, not only its text: ${table}`);
  const edited = whatWasEdited(session, before, live);
  let bytes: Uint8Array;
  try {
    // The date would make every save of the same text a new file.
    ({ bytes } = await saveYrsDocx(session, { updateModifiedDate: false }));
  } catch (error) {
    throw new Refused(`the engine cannot write it: ${reason(error)}`);
  }
  let parts = withoutPageNotes(unzipSync(bytes));
  let saved = await contentOf(zip(parts));
  const rewritten = lostParts(source, parts, edited).length > 0;
  for (const repair of [
    ...(rewritten ? [withUntouched] : []),
    withPictures,
    withSettings,
    withBreaks,
  ]) {
    const repaired = repair({ before, live, saved, source, parts, edited });
    if (repaired === parts) continue;
    parts = repaired;
    saved = await contentOf(zip(parts));
  }
  const wrong = difference(live.paragraphs, saved.paragraphs);
  if (wrong) throw new Refused(`the saved document would not say the same: ${wrong}`);
  const lost = lostParts(source, parts, edited);
  if (lost.length > 0)
    throw new Refused(`content nobody touched would be lost in ${lost.join(', ')}`);
  const odd = Object.keys(parts).find(
    (name) => /\.(?:xml|rels)$/.test(name) && FORBIDDEN.test(decoder.decode(parts[name])),
  );
  if (odd) throw new Refused(`a character no file can hold in ${odd}`);
  return zip(parts);
}

async function contentOf(document: Uint8Array): Promise<Content> {
  const session = await start(document, true);
  try {
    return read(session);
  } finally {
    session.destroy();
  }
}

/** One date for all files, so that the same document is the same bytes. */
const zip = (parts: Parts) => zipSync(parts, { mtime: new Date(1980, 0, 1) });

/** The editor changes the text in tables, not the tables; the repair would undo it without a word. */
const changedTable = (before: Content, live: Content) =>
  live.tables
    .entries()
    .find(([cell, settings]) => (before.tables.get(cell) ?? settings) !== settings)?.[0];

function whatWasEdited(session: YrsSession, before: Content, live: Content): Edited {
  const [paragraphs, removed, left, shortened] = [
    new Places(),
    new Places(),
    new Places(),
    new Places(),
  ];
  const plan = session.paragraphSavePlan();
  for (const { part, touched } of plan.touchedParts ?? [])
    touched.forEach((ordinal) => paragraphs.add(part, ordinal));
  for (const { part, changed } of [
    ...(plan.splicedParts ?? []),
    ...(plan.sectionSplicedParts ?? []),
  ]) {
    changed.forEach((ordinal) => paragraphs.add(part, ordinal));
  }
  // The plan does not say which paragraphs are gone, and in some documents not which only look other.
  const now = written(live);
  for (const [place, text] of written(before)) {
    const [part, ordinal] = [
      place.slice(0, place.lastIndexOf(' ')),
      Number(place.slice(place.lastIndexOf(' '))),
    ];
    (now.has(place) ? left : removed).add(part, ordinal);
    if (now.has(place) && now.get(place) !== text) paragraphs.add(part, ordinal);
  }
  const texts = textsByPlace(live);
  for (const { place, text } of before.paragraphs) {
    const rest = place && texts.get(`${place.part} ${place.ordinal}`);
    if (rest !== undefined && !holds(rest, text)) shortened.add(place!.part, place!.ordinal);
  }
  return { paragraphs, removed, left, shortened };
}

/** The text of each paragraph of the file, with the new ones after it, which may have been split off it. */
function textsByPlace({ paragraphs }: Content): Map<string, string> {
  const texts = new Map<string, string>();
  let last = '';
  for (const { place, text } of paragraphs) {
    if (place) last = `${place.part} ${place.ordinal}`;
    texts.set(last, (texts.get(last) ?? '') + text);
  }
  return texts;
}

/** Whether all characters of `text` are still there, in their order. */
function holds(rest: string, text: string): boolean {
  let at = 0;
  for (let index = 0; index < rest.length && at < text.length; index++)
    if (rest[index] === text[at]) at++;
  return at === text.length;
}

/** All there is to know about each paragraph that is in the file, by its place there. */
const written = ({ paragraphs }: Content) =>
  new Map(
    paragraphs.flatMap(({ place, paraId: _, ...rest }): [string, string][] =>
      place ? [[`${place.part} ${place.ordinal}`, JSON.stringify(rest)]] : [],
    ),
  );

class Places extends Map<string, Set<number>> {
  add(part: string, ordinal: number): void {
    if (!this.has(part)) this.set(part, new Set());
    this.get(part)!.add(ordinal);
  }
}

const reason = (error: unknown) => (error instanceof Error ? error.message : String(error));
