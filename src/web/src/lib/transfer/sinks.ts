import type { RewritableSink } from './download';
import type { DownloadSink } from './protocol';

/** A private browser file of an earlier download is kept at most this long (nothing tells the page when its save finished). */
export const STALE_AFTER_MS = 60 * 60 * 1000;
export const OPFS_PREFIX = 'dl-';
/** Unpacked and packed files are removed after their upload; those a closed tab left behind, after a day. */
export const SCRATCH_PREFIX = 'zip-';
const SCRATCH_STALE_AFTER_MS = 24 * 60 * 60 * 1000;

/** The Worker-only synchronous access handle (not in the DOM typings of this TypeScript version). */
interface SyncAccess {
  write(block: Uint8Array, options: { at: number }): number;
  truncate(size: number): void;
  flush(): void;
  close(): void;
}
interface SyncCapable {
  createSyncAccessHandle(): Promise<SyncAccess>;
}

/** The part of a directory handle the cleanup uses (the real one is `FileSystemDirectoryHandle`). */
export interface DirectoryLike {
  entries(): AsyncIterable<
    [string, { kind: string; getFile?: () => Promise<{ lastModified: number }> }]
  >;
  removeEntry(name: string): Promise<void>;
}

/** Removes the private files that are old enough for nobody to use them. */
export async function removeStale(directory: DirectoryLike, now: number): Promise<void> {
  for await (const [name, entry] of directory.entries()) {
    const scratch = name.startsWith(SCRATCH_PREFIX);
    if (!(scratch || name.startsWith(OPFS_PREFIX)) || entry.getFile === undefined) continue;
    const { lastModified } = await entry.getFile();
    if (now - lastModified > (scratch ? SCRATCH_STALE_AFTER_MS : STALE_AFTER_MS))
      await directory.removeEntry(name);
  }
}

/** Streams into a file the person chose in the save dialog; the browser keeps the bytes in a swap file until `close`. */
async function pickerSink(handle: FileSystemFileHandle): Promise<RewritableSink> {
  const writable = await handle.createWritable();
  let end = 0;
  // Always with the place: a rewrite moves the browser's own position.
  const put = (position: number, block: Uint8Array) =>
    writable.write({ type: 'write', position, data: block as Uint8Array<ArrayBuffer> });
  return {
    async write(block) {
      await put(end, block);
      end += block.length;
    },
    rewrite: put,
    async truncate(size) {
      await writable.truncate(size);
      end = size;
    },
    async commit() {
      await writable.close();
      return null;
    },
    async discard() {
      await writable.abort();
      // The dialog already created the (empty) file; remove it where the browser allows.
      const removable = handle as FileSystemFileHandle & { remove?: () => Promise<void> };
      await removable.remove?.();
    },
  };
}

/** Writes a private browser file (OPFS) with the Worker-only synchronous handle: no copy of the file in the heap. */
async function opfsSink(name: string): Promise<RewritableSink> {
  const root = await navigator.storage.getDirectory();
  try {
    await removeStale(root as unknown as DirectoryLike, Date.now());
  } catch (cause) {
    // Old files only cost disk space; the new download goes on.
    console.warn('Old private download files could not be removed.', cause);
  }
  const handle = await root.getFileHandle(name, { create: true });
  const access = await (handle as unknown as SyncCapable).createSyncAccessHandle();
  let end = 0;
  const put = (at: number, block: Uint8Array) => {
    if (access.write(block, { at }) !== block.length)
      throw new Error('The browser stored fewer bytes than were written.');
  };
  return {
    async write(block) {
      put(end, block);
      end += block.length;
    },
    rewrite: async (at, bytes) => put(at, bytes),
    async truncate(size) {
      access.truncate(size);
      end = size;
    },
    async commit() {
      access.flush();
      access.close();
      return handle.getFile();
    },
    async discard() {
      access.close();
      await root.removeEntry(name);
    },
  };
}

/** For a browser with neither. */
export function memorySink(): RewritableSink {
  let parts: Blob[] = [];
  return {
    async write(block) {
      parts.push(new Blob([block as Uint8Array<ArrayBuffer>]));
    },
    async rewrite(at, bytes) {
      let start = 0;
      let index = 0;
      for (; start + (parts[index]?.size ?? Infinity) <= at; index += 1)
        start += (parts[index] as Blob).size;
      const part = parts[index];
      const from = at - start;
      if (part === undefined || from + bytes.length > part.size)
        throw new Error('A rewrite must stay inside one earlier write.');
      const data = bytes as Uint8Array<ArrayBuffer>;
      parts[index] = new Blob([part.slice(0, from), data, part.slice(from + bytes.length)]);
    },
    async truncate(size) {
      let held = parts.reduce((sum, part) => sum + part.size, 0);
      while (held > size) {
        const last = parts.pop() as Blob;
        held -= last.size;
        if (held < size) {
          parts.push(last.slice(0, size - held));
          held = size;
        }
      }
    },
    async commit() {
      const file = new File(parts, 'download');
      parts = [];
      return file;
    },
    async discard() {
      parts = [];
    },
  };
}

export async function openSink(spec: DownloadSink): Promise<RewritableSink> {
  switch (spec.kind) {
    case 'picker':
      return pickerSink(spec.handle);
    case 'opfs':
      return opfsSink(spec.name);
    case 'memory':
      return memorySink();
  }
}
