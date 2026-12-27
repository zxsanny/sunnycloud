import type { ApiError } from '$lib/api';

/**
 * What the page hands to the transfer Worker, and what comes back. Everything here is structured-clone data.
 * `shareId`: the share that gives access to the target; null for the person's own files.
 */

export interface BatchEntry {
  stagedKey: string;
  parentId: string;
  name: string;
  clientMtime?: number;
  /** Set for a vault file: the wrapped key of its content. */
  clientMeta?: Record<string, unknown>;
  /** Set for an edit of an existing file: the revision the new content was made from. */
  baseRevision?: string;
}

export type BatchEntryResult =
  | { status: 'committed'; nodeId: string; revisionId: string; conflictCopy?: string }
  | { status: 'error'; code: string };

/** Why a download ended without a good file; the page maps it to the contract's `Failed` outcome. */
export type DownloadFailure =
  | 'HoldersOffline'
  | 'HashMismatch'
  | 'Forbidden'
  | 'NotFound'
  | 'Network'
  | 'SaveFailed'
  | 'Cancelled'
  /** A zip: more than this browser can hold. */
  | 'TooLarge'
  /** A zip: not one of its files could be read. */
  | 'NothingSaved';

/** Why one item is not in a zip. */
export type LeftOutReason =
  'HoldersOffline' | 'HashMismatch' | 'Forbidden' | 'NotFound' | 'Vault' | 'PathTooLong';
export interface LeftOut {
  path: string;
  reason: LeftOutReason;
}

/** Why a zip could not be read or made. */
export type ArchiveFailure =
  | DownloadFailure
  | LeftOutReason
  /** The file is not a zip, or is one that ends too early. */
  | 'NotAZip'
  /** A zip with a way of packing or locking that is not known here, or with too much in it. */
  | 'Unsupported'
  /** A file inside a zip does not match its checksum. */
  | 'Damaged'
  | 'NeedsPassword'
  | 'WrongPassword';

/** A file or folder on its way into a zip. */
export interface ZipItem {
  id: string;
  kind: 'file' | 'folder';
  name: string;
  size: number;
  hash: string | null;
  revision: string | null;
  /** Milliseconds since 1970. */
  modified: number;
  vault: boolean;
}

/** A file or folder inside a zip. `path` is safe to make; `at` is its place in the zip's own list. */
export interface ZipEntry {
  at: number;
  path: string;
  folder: boolean;
  /** Unpacked, as the zip says. */
  size: number;
  modified: number;
  encrypted: boolean;
}

/** A zip on the server: always one revision of it. */
export interface RemoteZip {
  source: ContentSource;
  size: number;
  hash: string;
}

/** Where one extracted file lies in the private file that holds all of them. */
export interface Extracted {
  path: string;
  start: number;
  size: number;
  modified: number;
}

/**
 * Which content route a download reads (each answers Range); for a share link `id` is its token. `shareId` reads a node
 * or revision through a share with the person (a vault shared with them).
 */
export type ContentSource = {
  kind: 'node' | 'revision' | 'share';
  id: string;
  shareId?: string | null;
};

/**
 * Where verified bytes go: a file the person chose in the save dialog, a private browser file (OPFS) for later, or the
 * browser's memory where it has neither.
 */
export type DownloadSink =
  | { kind: 'picker'; handle: FileSystemFileHandle }
  | { kind: 'opfs'; name: string }
  | { kind: 'memory' };

export type ToWorker =
  /** Sent first, or not at all: every upload of this Worker goes through a visitor's link. The token stays in memory. */
  | { type: 'link'; token: string }
  /**
   * Download and verify: read `size` bytes in ranged pulls, hash each 2 MiB block as it arrives, and keep the bytes
   * only if the roll-up equals `hash`. Nothing is kept in memory but the block being read.
   */
  | {
      type: 'download';
      job: string;
      source: ContentSource;
      size: number;
      hash: string;
      sink: DownloadSink;
    }
  /** One zip of the files and folders, each file checked like a download. `maxBytes`: the most this browser can hold. */
  | {
      type: 'zip';
      job: string;
      shareId: string | null;
      items: ZipItem[];
      sink: DownloadSink;
      maxBytes: number | null;
    }
  | { type: 'zipList'; job: string; zip: RemoteZip }
  /** Takes the entries out of a zip, all into one private file. */
  | {
      type: 'unzip';
      job: string;
      zip: RemoteZip;
      entries: number[];
      password: string | null;
      sink: DownloadSink;
      maxBytes: number | null;
    }
  /**
   * Makes a zip of the items, or a copy of the zip `into` with the items added; `copy` is where that zip is kept
   * meanwhile. With a password every added file is encrypted with AES-256.
   */
  | {
      type: 'pack';
      job: string;
      shareId: string | null;
      items: ZipItem[];
      password: string | null;
      into: { zip: RemoteZip; copy: DownloadSink } | null;
      sink: DownloadSink;
      maxBytes: number | null;
    }
  /** Small file (at most one block): hash, then `PUT /staged-uploads/{key}`. */
  | { type: 'stage'; job: string; shareId: string | null; file: Blob; stagedKey?: string }
  /** `POST /commits:batch`. The commit ID is made here (sync-core-wasm) and handed back so a retry reuses it. */
  | {
      type: 'batch';
      batch: string;
      shareId: string | null;
      commitId?: string;
      entries: BatchEntry[];
    }
  /** Large file: hash every block, open a session, send blocks on up to `lanes` lanes, commit. */
  | {
      type: 'upload';
      job: string;
      shareId: string | null;
      file: Blob;
      parentId: string;
      name: string;
      lanes: number;
      clientKey?: string;
      clientMtime?: number;
      clientMeta?: Record<string, unknown>;
      /** Set for a new version of an existing file: the revision it was made from. */
      baseRevision?: string;
    }
  /**
   * The file of a stopped large upload, selected again: read the session, send only the blocks it lacks. The
   * blocklist comes from the resume record (it saves the hash pass); the server still checks every block.
   */
  | {
      type: 'resume';
      job: string;
      shareId: string | null;
      file: Blob;
      parentId: string;
      name: string;
      lanes: number;
      clientKey: string;
      sessionId: string;
      blocklist: string[];
      clientMtime?: number;
    }
  | { type: 'cancel'; job: string };

export type LocalReason =
  | 'FileUnreadable'
  | 'FileChanged'
  | 'SessionGone'
  | 'BlockRetriesExhausted'
  | 'RestartLimit'
  | 'Internal';

/** Why something failed: the server's answer, or a problem on this side. */
export type Failure = { kind: 'api'; error: ApiError } | { kind: 'local'; reason: LocalReason };

export type ArchiveMessage = Extract<ToWorker, { type: 'zipList' | 'unzip' | 'pack' }>;

export type FromWorker =
  | { type: 'ready' }
  | { type: 'fatal'; message: string }
  | { type: 'staged'; job: string; stagedKey: string }
  | { type: 'stageFailed'; job: string; stagedKey: string; failure: Failure }
  | { type: 'batchDone'; batch: string; commitId: string; entries: BatchEntryResult[] }
  | { type: 'batchFailed'; batch: string; commitId: string; failure: Failure }
  /** A session exists for this job: the page keeps a resume record until the upload ends. */
  | { type: 'session'; job: string; clientKey: string; sessionId: string; blocklist: string[] }
  /** The session of a resumed job was read; `resentBytes` is the most it may send a second time (see `resentBytes`). */
  | { type: 'resumed'; job: string; resentBytes: number }
  | {
      type: 'progress';
      job: string;
      phase: 'preparing' | 'sending';
      bytesDone: number;
      lanes: number;
    }
  | {
      type: 'done';
      job: string;
      clientKey: string;
      /** Null when the server already held this exact content (`nothing_to_send`). */
      nodeId: string | null;
      revisionId: string;
      /** The file had changed since `baseRevision`: one of the two contents has a conflict-copy name now. */
      conflictCopy: boolean;
    }
  | { type: 'failed'; job: string; clientKey: string | null; failure: Failure }
  | { type: 'cancelled'; job: string }
  | { type: 'downloadProgress'; job: string; bytesDone: number }
  /** The folders of a zip were read: from here on its size is known. */
  | {
      type: 'zipProgress';
      job: string;
      bytesDone: number;
      size: number;
      files: { done: number; total: number };
    }
  /**
   * The roll-up matched and the bytes are saved. `file` is set for every sink but the save dialog's: the page hands it
   * to the browser. `leftOut`: what is not in the zip.
   */
  | { type: 'downloadDone'; job: string; file?: File; leftOut?: LeftOut[] }
  | { type: 'downloadFailed'; job: string; reason: DownloadFailure; leftOut?: LeftOut[] }
  | { type: 'zipListed'; job: string; entries: ZipEntry[] }
  | { type: 'archiveProgress'; job: string; bytesDone: number; size: number }
  | { type: 'unzipped'; job: string; file: File; files: Extracted[]; folders: string[] }
  | { type: 'packed'; job: string; file: File }
  /** `path`: the file it is about. */
  | { type: 'archiveFailed'; job: string; reason: ArchiveFailure; path?: string };
