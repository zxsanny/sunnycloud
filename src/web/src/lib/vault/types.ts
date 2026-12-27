import type { Api } from '$lib/api';
import type {
  DownloadEnv,
  SaveResult,
  SaveTarget,
  SealedUpload,
  SealedUploadStarted,
} from '$lib/transfer';
import type { VaultClient } from './client';
import type { KnownRecord } from './known';

/**
 * `missing`: the account has no vault at this address. `trashed`: the vault's folder was deleted and can still be
 * restored from the trash (ADR-008). `ended`: the vault was shared with the person and is not any more (or the share is
 * not of a vault).
 */
export type VaultPhase =
  | 'loading'
  | 'failed'
  | 'missing'
  | 'create'
  | 'recovery'
  | 'locked'
  | 'replaced'
  | 'open'
  | 'trashed'
  | 'ended';

/** A file on its way into the vault or out of it. */
export interface VaultJob {
  id: string;
  name: string;
  parentId: string;
  direction: 'in' | 'out';
  state: 'waiting' | 'encrypting' | 'sending' | 'decrypting' | 'failed';
  size: number;
  bytesDone: number;
  error?: string;
  /** The upload of the encrypted file, once it is on its way. */
  uploadId?: string;
}

export interface VaultDeps {
  api: Api;
  client: VaultClient;
  /** The signed-in account, read from the server when it is not known yet. */
  accountId: () => Promise<string | null>;
  /** What the browser remembers of one vault: the account's own, or one shared with the person. */
  record: (accountId: string, vaultId: string, shared: boolean) => KnownRecord;
  upload: (file: SealedUpload) => Promise<SealedUploadStarted>;
  /** Stores the next version of a file that is encrypted already. */
  save: (content: Blob, target: SaveTarget) => Promise<SaveResult>;
  cancelUpload: (id: string) => void;
  /** Bytes of an upload that the server has. */
  uploaded: (id: string) => number;
  download: DownloadEnv;
  /** Waits before a request is tried again; tests wait for nothing. */
  pause?: (ms: number) => Promise<void>;
}
