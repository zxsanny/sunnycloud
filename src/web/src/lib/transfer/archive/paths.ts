import { FolderNames, safeName } from '../zipNames';

/** A zip can name folders as deep as it likes; no computer and no person needs more. */
const MAX_DEPTH = 100;

/** Refused by the server: control characters, and marks that make `gpj.exe` read as `exe.jpg`. */
const REFUSED = /[\u0080-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/g;

/** The path of an entry as its parts; a `\` separates too, as old Windows programs write it. */
const partsOf = (name: string) => name.split(/[/\\]/).filter((part) => part !== '' && part !== '.');

/**
 * Gives every entry of a zip a path that is safe to make: no part leads out of the folder, and no two entries get the
 * same one. The same entries in the same order always give the same paths. Null for one that is nested too deep.
 */
export class EntryPaths {
  /** The names in a folder that is made, by its path. */
  private readonly names = new Map<string, FolderNames>();
  /** The path a folder of the zip is made at, by its own path. */
  private readonly folders = new Map<string, string>([['', '']]);

  of(name: string, folder: boolean): string | null {
    const parts = partsOf(name);
    const last = parts.length - (folder ? 0 : 1);
    if (parts.length > MAX_DEPTH) return null;
    let parent = '';
    for (let depth = 1; depth <= last; depth += 1) {
      const key = parts.slice(0, depth).join('/');
      let made = this.folders.get(key);
      if (made === undefined) {
        made = this.free(parent, parts[depth - 1] as string, 'folder');
        this.folders.set(key, made);
      }
      parent = made;
    }
    return folder ? parent : this.free(parent, parts.at(-1) ?? '_', 'file');
  }

  private free(parent: string, name: string, kind: 'file' | 'folder'): string {
    let names = this.names.get(parent);
    if (names === undefined) this.names.set(parent, (names = new FolderNames()));
    return (
      (parent === '' ? '' : `${parent}/`) + names.free(safeName(name.replace(REFUSED, '_')), kind)
    );
  }
}
