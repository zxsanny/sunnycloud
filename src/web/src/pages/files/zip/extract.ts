import type { ZipEntry } from '$lib/transfer';

/** A line of one folder of the zip. A folder that is only named in the paths of its files is a line too. */
export interface ZipRow {
  name: string;
  path: string;
  folder: boolean;
  /** Of everything in it. */
  size: number;
  encrypted: boolean;
}

const below = (path: string, folder: string) => folder === '' || path.startsWith(`${folder}/`);

const byName = new Intl.Collator(undefined, { numeric: true });

/** What lies directly in `folder` ('' is the top): folders first, then by name. */
export function rowsOf(entries: ZipEntry[], folder: string): ZipRow[] {
  const rows = new Map<string, ZipRow>();
  const start = folder === '' ? 0 : folder.length + 1;
  for (const entry of entries) {
    if (!below(entry.path, folder)) continue;
    const end = entry.path.indexOf('/', start);
    const path = end === -1 ? entry.path : entry.path.slice(0, end);
    const row = rows.get(path);
    if (row) {
      row.size += entry.size;
      row.encrypted ||= entry.encrypted;
    } else {
      rows.set(path, {
        name: path.slice(start),
        path,
        folder: entry.folder || end !== -1,
        size: entry.size,
        encrypted: entry.encrypted,
      });
    }
  }
  return [...rows.values()].sort(
    (a, b) => Number(b.folder) - Number(a.folder) || byName.compare(a.name, b.name),
  );
}

export interface Extraction {
  entries: ZipEntry[];
  /** The new folder beside the zip, or null: a single file goes beside the zip itself. */
  into: string | null;
  /** The start of every path that is left away. */
  strip: string;
}

/**
 * What to unpack for the chosen rows of `folder`, or for all of them, and where it goes: one file beside the zip,
 * anything else into one new folder. When that would hold nothing but a folder, it is that folder.
 */
export function planExtraction(
  entries: ZipEntry[],
  folder: string,
  chosen: ZipRow[],
  zipName: string,
): Extraction {
  const [only] = chosen;
  const strip = folder === '' ? '' : `${folder}/`;
  const paths = new Set(chosen.map(({ path }) => path));
  const picked = entries.filter(({ path }) => {
    const end = path.indexOf('/', strip.length);
    return below(path, folder) && paths.has(end === -1 ? path : path.slice(0, end));
  });
  if (only === undefined || chosen.length > 1)
    return { entries: picked, into: zipName.replace(/\.zip$/i, ''), strip };
  return only.folder
    ? { entries: picked, into: only.name, strip: `${only.path}/` }
    : { entries: picked, into: null, strip };
}
