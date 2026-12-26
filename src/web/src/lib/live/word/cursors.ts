import type { YrsSelection, YrsSession } from '@betteroffice/docx/yrs';

/** The part of the document in UTF-8, then both ends of the selection, all but the last behind a length byte. */
export function encodeCursor(session: YrsSession): Uint8Array | null {
  const cursor = session.encodeSelection();
  if (!cursor) return null;
  const story = new TextEncoder().encode(cursor.story);
  const { anchor, head } = cursor;
  // The server passes 256 bytes on; a cell deep inside tables may have a longer name.
  if (story.length + anchor.length + head.length > 250) return null;
  return Uint8Array.from([story.length, ...story, anchor.length, ...anchor, ...head]);
}

/** Null for a place that is not in this copy (yet), and for bytes that are no selection. */
export function decodeCursor(session: YrsSession, bytes: Uint8Array): YrsSelection | null {
  const story = 1 + (bytes[0] ?? 0);
  const anchor = story + 1 + (bytes[story] ?? 0);
  if (bytes.length <= anchor) return null;
  try {
    return session.resolveSelection({
      story: new TextDecoder().decode(bytes.subarray(1, story)),
      anchor: bytes.slice(story + 1, anchor),
      head: bytes.slice(anchor),
    });
  } catch (cause) {
    // Another person's page sent it: nothing to show, and no reason to stop editing.
    console.warn('Ignoring a cursor that cannot be read', cause);
    return null;
  }
}
