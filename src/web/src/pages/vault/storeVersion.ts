import type { Stored } from '$lib/live/room';
import type { OpenFile } from '$lib/vault';

/** Encrypts and stores an edited file of the open vault, in the words of a room. */
export async function storeVersion(
  file: OpenFile,
  content: Uint8Array,
  baseRevision: string,
  signal: AbortSignal,
): Promise<Stored> {
  const blob = new Blob([content as Uint8Array<ArrayBuffer>]);
  const saved = await file.save(blob, baseRevision, signal);
  if (!saved.ok) {
    console.warn('The file could not be encrypted.', saved.failure.code);
    return { ok: false, trouble: 'Other' };
  }
  if (saved.value.ok) {
    const { revisionId, conflictCopy } = saved.value.value;
    return { ok: true, revisionId, conflictCopy };
  }
  const { code } = saved.value.error;
  console.warn('The file could not be stored.', code);
  if (code === 'QuotaExceeded' || code === 'FreeSpaceFloor')
    return { ok: false, trouble: 'NoSpace' };
  return {
    ok: false,
    trouble: code === 'ParentNotFound' || code === 'NoAccess' ? 'Gone' : 'Other',
  };
}
