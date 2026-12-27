import type { ContentSource, DownloadFailure, DownloadSink } from '$lib/transfer/parts';

/** What the page asks of the vault Worker. Keys exist only in the Worker; none of these messages holds one. */

export type EntryKindName = 'file' | 'folder';

/** A name as the server lists it, and what it stands for. `null`: nobody who holds this vault's key wrote it. */
export interface OpenedName {
  name: string;
  /** What the server put after the sealed name of a conflict copy, such as ` (conflict copy …)`; else empty. */
  serverSuffix: string;
}

export interface SealedFile {
  /** The encrypted content. */
  content: Blob;
  /** The encrypted name. */
  name: string;
  /** `client_meta` of the revision. */
  envelope: string;
}

/** A file of the vault as the server has it. */
export interface Encrypted {
  listed: string;
  envelope: string;
  source: ContentSource;
  size: number;
  hash: string;
  job: string;
}

export interface Calls {
  checkPassphrase: { args: { passphrase: string }; result: null };
  generatePassphrase: { args: object; result: string };
  create: {
    args: { passphrase: string; name: string };
    result: { header: Uint8Array; recoveryKey: string; known: Uint8Array };
  };
  unlock: {
    args: {
      header: Uint8Array;
      secret: string;
      with: 'passphrase' | 'recovery';
      known: Uint8Array | null;
    };
    result: { known: Uint8Array };
  };
  changePassphrase: {
    args: { header: Uint8Array; passphrase: string; known: Uint8Array | null };
    result: { header: Uint8Array; known: Uint8Array };
  };
  /** `passphrase` is the present one: it must open `header`. The key is the only copy, to show once. */
  newRecoveryKey: {
    args: { header: Uint8Array; passphrase: string; known: Uint8Array | null };
    result: { header: Uint8Array; known: Uint8Array; recoveryKey: string };
  };
  openNames: {
    args: { entries: { listed: string; kind: EntryKindName }[] };
    result: (OpenedName | null)[];
  };
  sealFolderName: { args: { name: string }; result: string };
  /** The new name of an entry: a file keeps the id that its present name holds. */
  renameEntry: { args: { listed: string; kind: EntryKindName; name: string }; result: string };
  encryptFile: {
    args: { file: Blob; name: string; maxBytes: number; job: string };
    result: SealedFile;
  };
  /** The next version of a file: it keeps the id and the name that `listed` holds, under a new key. */
  encryptVersion: {
    args: { file: Blob; listed: string; maxBytes: number };
    result: { content: Blob; envelope: string };
  };
  decryptFile: {
    args: Encrypted & { sink: DownloadSink };
    /** The file, when the browser still has to save it. */
    result: { file: File | null };
  };
  /** Starts the zip of a whole vault; one at a time. */
  zipOpen: { args: { sink: DownloadSink }; result: null };
  /** `modified` is in milliseconds since 1970. */
  zipFolder: { args: { path: string; modified: number }; result: null };
  /** Puts a file into the zip once all of it was checked. One that was altered or cut short adds nothing. */
  zipFile: { args: Encrypted & { path: string; modified: number }; result: null };
  zipFinish: { args: object; result: { file: File | null } };
  /** Ends the zip, and the files on their way into it. */
  zipAbort: { args: object; result: null };
}

export type CallName = keyof Calls;
export type Args<N extends CallName> = Calls[N]['args'];
export type Answer<N extends CallName> = Calls[N]['result'];

export type Request = {
  [N in CallName]: { id: number; call: N; args: Args<N> };
}[CallName];

/**
 * Why a call failed: the name of the vault core's error, why a download ended, or `NameNotAllowed` with the rule.
 * Never the text of an error: it could hold something that was typed.
 */
export interface VaultFailure {
  code: string;
  detail?: string | number;
}

export type FromVault =
  | { type: 'ready' }
  | { type: 'fatal' }
  | { type: 'answer'; id: number; ok: true; value: unknown }
  | { type: 'answer'; id: number; ok: false; failure: VaultFailure }
  | { type: 'progress'; job: string; bytesDone: number };

export type DownloadEnd = DownloadFailure;
