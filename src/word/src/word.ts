// A Word document as shared state, and back. The engine is `@betteroffice/docx`; the state is a Yrs document that the
// server merges without knowing what is in it.

import { createYrsSession, saveYrsDocx, type YrsSession } from '@betteroffice/docx/yrs';
import { unzipSync, zipSync } from 'fflate';

import { difference, paragraphs } from './content.ts';
import { placesOf, withBreaks, withoutPageNotes, withPictures, withUntouched, type Place } from './repair.ts';
import { lostParts, type Edited, type Parts } from './untouched.ts';

/** The author of the state a room starts with. */
const SERVER = 1;

/** Bytes of a document with all its parts unpacked. */
const MOST_UNPACKED = 256 << 20;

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

/** The parts of a document. The sizes it names are the most each part is given, so they are added up first. */
function unpacked(document: Uint8Array): Parts {
  let size = 0;
  try {
    return unzipSync(document, {
      filter: ({ originalSize }) => {
        size += originalSize;
        if (size > MOST_UNPACKED) throw new Error('too large');
        return true;
      },
    });
  } catch (error) {
    throw new Unreadable(`not a package of parts: ${reason(error)}`);
  }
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

async function write(session: YrsSession, original: Uint8Array, source: Parts): Promise<Uint8Array> {
  let edited = whatWasEdited(session);
  let bytes: Uint8Array;
  try {
    // The date would make every save of the same text a new file.
    ({ bytes } = await saveYrsDocx(session, { updateModifiedDate: false }));
  } catch (error) {
    throw new Refused(`the engine cannot write it: ${reason(error)}`);
  }
  let parts = withoutPageNotes(unzipSync(bytes));
  if (lostParts(source, parts, edited).length > 0) {
    edited = await comparedWith(original, session, edited);
    parts = await reopened(parts, (saved) => withUntouched(session, saved, source, parts, edited));
  }
  parts = withPictures(source, parts);
  const compared = (saved: YrsSession) => difference(paragraphs(session), paragraphs(saved));
  let wrong = await reopened(parts, (saved) => {
    const complete = withBreaks(session, saved, parts, edited);
    if (complete === parts) return compared(saved);
    parts = complete;
    return undefined;
  });
  if (wrong === undefined) wrong = await reopened(parts, compared);
  if (wrong) throw new Refused(`the saved document would not say the same: ${wrong}`);
  const lost = lostParts(source, parts, edited);
  if (lost.length > 0) throw new Refused(`content nobody touched would be lost in ${lost.join(', ')}`);
  return zip(parts);
}

async function reopened<T>(parts: Parts, use: (saved: YrsSession) => T): Promise<T> {
  const saved = await start(zip(parts), true).catch((error: unknown) => {
    throw new Refused(`the saved document cannot be read: ${reason(error)}`);
  });
  try {
    return use(saved);
  } finally {
    saved.destroy();
  }
}

/** One date for all files, so that the same document is the same bytes. */
const zip = (parts: Parts) => zipSync(parts, { mtime: new Date(1980, 0, 1) });

function whatWasEdited(session: YrsSession): Edited {
  const plan = session.paragraphSavePlan();
  const parts = [
    ...(plan.touchedParts ?? []).map(({ part, touched }) => ({ part, ordinals: touched })),
    ...[...(plan.splicedParts ?? []), ...(plan.sectionSplicedParts ?? [])].map(({ part, changed }) => ({ part, ordinals: changed })),
  ];
  return { paragraphs: byPart(parts), removed: new Map(), left: new Map() };
}

/** What the plan of the engine does not say: which paragraphs are gone, and in some documents, which only look other. */
async function comparedWith(original: Uint8Array, session: YrsSession, edited: Edited): Promise<Edited> {
  const before = await start(original, true);
  try {
    const [was, is] = [written(before), written(session)];
    const places = (keep: (key: string) => boolean) =>
      byPart(was.entries().filter(([key]) => keep(key)).map(([, { part, ordinal }]) => ({ part, ordinals: [ordinal] })));
    const changed = places((key) => is.has(key) && is.get(key)!.text !== was.get(key)!.text);
    const all = [...edited.paragraphs, ...changed].map(([part, ordinals]) => ({ part, ordinals: [...ordinals] }));
    return { paragraphs: byPart(all), removed: places((key) => !is.has(key)), left: places((key) => is.has(key)) };
  } finally {
    before.destroy();
  }
}

/** All there is to know about each paragraph that is in the file, by its place there. */
function written(session: YrsSession): Map<string, Place & { text: string }> {
  const places = placesOf(session);
  return new Map(
    paragraphs(session).flatMap(({ story, paraId, ...rest }) => {
      const place = places.get(`${story} ${paraId}`);
      return place ? [[`${place.part} ${place.ordinal}`, { ...place, text: JSON.stringify(rest) }]] : [];
    }),
  );
}

function byPart(places: Iterable<{ part: string; ordinals: number[] }>): Map<string, Set<number>> {
  const found = new Map<string, Set<number>>();
  for (const { part, ordinals } of places) found.set(part, new Set([...(found.get(part) ?? []), ...ordinals]));
  return found;
}

const reason = (error: unknown) => (error instanceof Error ? error.message : String(error));
