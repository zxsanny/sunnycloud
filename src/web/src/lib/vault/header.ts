import type { Api } from '$lib/api';
import type { VaultResult } from './client';
import type { VaultFailure } from './protocol';

/** The vault header as the server has it, with its tag for `If-Match`. */
export interface StoredHeader {
  bytes: Uint8Array;
  etag: string;
}

/** How a change of the header ended: a passphrase change or a new recovery key. */
export type HeaderEnd = 'changed' | 'changedElsewhere' | VaultFailure;

export const toBase64 = (bytes: Uint8Array) =>
  btoa(Array.from(bytes, (b) => String.fromCharCode(b)).join(''));
export const fromBase64 = (text: string) =>
  Uint8Array.from(atob(text), (char) => char.charCodeAt(0));

interface Put {
  api: Pick<Api, 'putVaultHeader'>;
  vaultId: string;
  /** The header the Worker changed. */
  header: StoredHeader;
  /** Reads the server's header again: the store keeps it; null when it could not. */
  reread: () => Promise<StoredHeader | null>;
}

/**
 * Sends the next header the Worker made, only over the one it was made from. Another tab or device that changed the
 * header first makes it `changedElsewhere`: the Worker refused the older header, or the server the tag. `next` is
 * the header the server now has, when this one was accepted.
 */
export async function putNextHeader(
  made: VaultResult<{ header: Uint8Array }>,
  { api, vaultId, header, reread }: Put,
): Promise<{ end: HeaderEnd; next?: StoredHeader }> {
  if (!made.ok) {
    // Another tab of this browser changed it and remembered that, so the header of this tab is the old one.
    if (made.failure.code !== 'HeaderRolledBack') return { end: made.failure };
    const newer = await reread();
    return {
      end: newer !== null && newer.etag !== header.etag ? 'changedElsewhere' : made.failure,
    };
  }
  const put = await api.putVaultHeader(vaultId, toBase64(made.value.header), header.etag);
  if (put.ok) return { end: 'changed', next: { bytes: made.value.header, etag: put.value.etag } };
  if (put.error.code !== 'precondition_failed') return { end: { code: 'Network' } };
  return { end: (await reread()) === null ? { code: 'Network' } : 'changedElsewhere' };
}
