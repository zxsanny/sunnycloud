import type { Scratch } from './archives';
import type { DownloadEnv } from './downloadPlan';
import { removeStale, SCRATCH_PREFIX, type DirectoryLike } from './sinks';

interface PickerWindow {
  showSaveFilePicker?: (options: { suggestedName: string }) => Promise<FileSystemFileHandle>;
}

/** Private browser files for what is unpacked and packed; undefined in a browser that has none. */
export function browserScratch(): Scratch | undefined {
  if (typeof navigator.storage?.getDirectory !== 'function') return undefined;
  return {
    open: () => ({ kind: 'opfs', name: `${SCRATCH_PREFIX}${crypto.randomUUID()}` }),
    room: () => browserDownloadEnv().freeStorage(),
    async drop(sink) {
      if (sink.kind !== 'opfs') return;
      const root = await navigator.storage.getDirectory();
      try {
        await root.removeEntry(sink.name);
      } catch (cause) {
        // The Worker removes the file of a job that failed; it may have been first.
        if (!(cause instanceof DOMException && cause.name === 'NotFoundError')) throw cause;
      }
    },
  };
}

/** What a tab that was closed left behind can be the content of a protected zip, so it goes at the next visit. */
export async function removeOldPrivateFiles(): Promise<void> {
  if (typeof navigator.storage?.getDirectory !== 'function') return;
  try {
    const root = await navigator.storage.getDirectory();
    await removeStale(root as unknown as DirectoryLike, Date.now());
  } catch (cause) {
    console.warn('Old private files could not be removed.', cause);
  }
}

/** The URL of a verified file is released this long after the click: the browser has started its save by then. */
const RELEASE_AFTER_MS = 60_000;

/**
 * What this browser can do for a download. Chromium has the save dialog. The OPFS ranged pull is the mechanism the
 * spike S12 (AZ-3931) measured as passing in Firefox; no run in Safari exists yet, so Safari is not counted.
 */
export function browserDownloadEnv(): DownloadEnv {
  const scope = globalThis as PickerWindow;
  return {
    pickFile:
      typeof scope.showSaveFilePicker === 'function'
        ? (name) =>
            (scope.showSaveFilePicker as NonNullable<PickerWindow['showSaveFilePicker']>)({
              suggestedName: name,
            })
        : undefined,
    opfsVerified: () =>
      typeof navigator.storage?.getDirectory === 'function' &&
      /\bFirefox\//.test(navigator.userAgent),
    async freeStorage() {
      const estimate = await navigator.storage?.estimate?.();
      return estimate?.quota !== undefined && estimate.usage !== undefined
        ? estimate.quota - estimate.usage
        : null;
    },
    saveFile(source, name) {
      const url = typeof source === 'string' ? source : URL.createObjectURL(source);
      const link = document.createElement('a');
      link.href = url;
      link.download = name;
      document.body.append(link);
      link.click();
      link.remove();
      if (typeof source !== 'string') setTimeout(() => URL.revokeObjectURL(url), RELEASE_AFTER_MS);
    },
  };
}
