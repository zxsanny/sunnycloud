// Not the barrel of `$lib/files`: the Worker uses this file and must not load the code of the pages.
import { nameKey } from '$lib/files/names';

const MAX_PATH_BYTES = 0xffff;
/** What the file systems of Linux, macOS and Windows take, whichever way they count. A name in a vault can be longer. */
const MAX_SAVED_BYTES = 255;
/** A longer end after the last dot is not an extension. */
const MAX_EXTENSION_BYTES = 64;

const bytesOf = (text: string) => new TextEncoder().encode(text).length;

/**
 * A name as one harmless part of a path. Somebody who can edit the vault can seal any name, also one that would leave
 * the folder it is unpacked into.
 */
export function safeName(name: string): string {
  // eslint-disable-next-line no-control-regex
  const safe = name.replace(/[/\\\u0000-\u001f\u007f]/g, '_');
  return /^\.{0,2}$/.test(safe) ? '_'.repeat(Math.max(1, safe.length)) : safe;
}

export const fitsZip = (path: string) => bytesOf(path) < MAX_PATH_BYTES;

/** `name` as a harmless one, with `added` before its extension, the rest cut to what every computer can save. */
export function savedName(name: string, kind: string, added = ''): string {
  const dot = kind === 'file' ? name.lastIndexOf('.') : -1;
  const isExtension = dot > 0 && bytesOf(name.slice(dot)) <= MAX_EXTENSION_BYTES;
  const end = added + (isExtension ? name.slice(dot) : '');
  let room = MAX_SAVED_BYTES - bytesOf(end);
  let stem = isExtension ? name.slice(0, dot) : name;
  if (bytesOf(stem) > room) {
    let kept = '';
    // By character: half of an emoji is not a name.
    for (const character of stem) {
      room -= bytesOf(character);
      if (room < 0) break;
      kept += character;
    }
    stem = kept.trimEnd();
  }
  // Last: a cut can leave `..` of a name that was harmless when it was whole.
  return safeName(stem + end);
}

/** The names of one folder. Two that a computer may take for one get a number: the vault's server cannot compare them. */
export class FolderNames {
  private readonly taken = new Set<string>();
  /** Where to go on counting: a zip can hold the same name a hundred thousand times. */
  private readonly next = new Map<string, number>();

  free(name: string, kind: string): string {
    let free = savedName(name, kind);
    const wanted = nameKey(free);
    if (this.taken.has(wanted)) {
      let count = this.next.get(wanted) ?? 2;
      do free = savedName(name, kind, ` (${count++})`);
      while (this.taken.has(nameKey(free)));
      this.next.set(wanted, count);
    }
    this.taken.add(nameKey(free));
    return free;
  }
}
