import type { UploadSource } from '$lib/transfer';

/** The parts of the browser's file and folder entries a drop walk uses (Chromium, Firefox and Safari have them). */
export interface DropEntry {
  isDirectory: boolean;
  fullPath: string;
  file?: (success: (file: File) => void, failure?: (error: DOMException) => void) => void;
  createReader?: () => {
    readEntries(
      success: (entries: DropEntry[]) => void,
      failure?: (error: DOMException) => void,
    ): void;
  };
}

/** What was dropped: plain files, and the entries of dropped folders (read later, after the drop event). */
export interface Dropped {
  files: File[];
  folders: DropEntry[];
}

export type DropRead =
  | { kind: 'ok'; sources: UploadSource[]; emptyFolders: string[] }
  | { kind: 'tooMany'; count: number };

/**
 * Reads a drop while its event runs: the browser gives the items only then. Folder entries stay usable after it.
 */
export function droppedOf(transfer: DataTransfer | null): Dropped {
  const dropped: Dropped = { files: [], folders: [] };
  for (const item of transfer?.items ?? []) {
    if (item.kind !== 'file') continue;
    const entry = item.webkitGetAsEntry?.() as DropEntry | null | undefined;
    if (entry?.isDirectory) {
      dropped.folders.push(entry);
      continue;
    }
    const file = item.getAsFile();
    if (file) dropped.files.push(file);
  }
  return dropped;
}

/**
 * Walks the dropped folders: every file with its path below the drop (`Top/sub/a.txt`), and every folder that holds
 * nothing (only a drop can upload one). Stops at the first file over `limit` (16 §5 "Selection limit").
 */
export async function readDropped(dropped: Dropped, limit: number): Promise<DropRead> {
  const sources: UploadSource[] = dropped.files.map((file) => ({ file }));
  const emptyFolders: string[] = [];
  const pending = [...dropped.folders];
  for (let entry = pending.shift(); entry !== undefined; entry = pending.shift()) {
    if (!entry.isDirectory) {
      if (sources.length >= limit) return { kind: 'tooMany', count: sources.length + 1 };
      sources.push({ file: await fileOf(entry), relativePath: pathOf(entry) });
      continue;
    }
    const children = await childrenOf(entry);
    if (children.length === 0) emptyFolders.push(pathOf(entry));
    pending.unshift(...children);
  }
  return { kind: 'ok', sources, emptyFolders };
}

function pathOf(entry: DropEntry): string {
  return entry.fullPath.split('/').filter(Boolean).join('/');
}

function fileOf(entry: DropEntry): Promise<File> {
  return new Promise((resolve, reject) => {
    if (!entry.file) {
      reject(new Error(`${entry.fullPath} is neither a file nor a folder`));
      return;
    }
    entry.file(resolve, reject);
  });
}

/** `readEntries` answers in pieces (100 at a time in Chromium) until it answers with none. */
async function childrenOf(entry: DropEntry): Promise<DropEntry[]> {
  const reader = entry.createReader?.();
  if (!reader) return [];
  const all: DropEntry[] = [];
  for (;;) {
    const part = await new Promise<DropEntry[]>((resolve, reject) =>
      reader.readEntries(resolve, reject),
    );
    if (part.length === 0) return all;
    all.push(...part);
  }
}
