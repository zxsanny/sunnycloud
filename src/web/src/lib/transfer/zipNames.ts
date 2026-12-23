// Not the barrel of `$lib/files`: the Worker uses this file and must not load the code of the pages.
import { nameKey } from '$lib/files/names';

const MAX_NAME_BYTES = 0xffff;

/**
 * A name as one harmless part of a path. Somebody who can edit the vault can seal any name, also one that would leave
 * the folder it is unpacked into.
 */
export function safeName(name: string): string {
  // eslint-disable-next-line no-control-regex
  const safe = name.replace(/[/\\\u0000-\u001f\u007f]/g, '_');
  return /^\.{0,2}$/.test(safe) ? '_'.repeat(Math.max(1, safe.length)) : safe;
}

export const fitsZip = (path: string) => new TextEncoder().encode(path).length < MAX_NAME_BYTES;

/** The names of one folder. Two that a computer may take for one get a number: the vault's server cannot compare them. */
export class FolderNames {
  private readonly taken = new Set<string>();

  free(name: string, kind: string): string {
    const dot = kind === 'file' ? name.lastIndexOf('.') : -1;
    const [stem, end] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
    let free = name;
    for (let count = 2; this.taken.has(nameKey(free)); count += 1)
      free = `${stem} (${count})${end}`;
    this.taken.add(nameKey(free));
    return free;
  }
}
