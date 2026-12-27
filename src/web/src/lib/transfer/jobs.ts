import type { Api } from '$lib/api';
import type { DownloadEnv, DownloadOutcome } from './downloadPlan';
import type { Scratch } from './archives';
import type { UploadError } from './errors';
import type { FromWorker, LeftOut, ToWorker } from './protocol';
import type { FolderMaker } from './folders';
import type { ResumePort, ResumeRecord } from './resume';

/** The few members of a Worker the service uses; Node tests give it an in-process engine instead. */
export interface WorkerLike {
  postMessage(message: ToWorker): void;
  onmessage: ((event: { data: FromWorker }) => void) | null;
  onerror: ((event: unknown) => void) | null;
  terminate(): void;
}

export interface JobProgress {
  id: string;
  direction: 'upload' | 'download';
  name: string;
  parentId: string;
  /** Uploads: the share the target folder is reached through; null for the person's own folders. */
  shareId?: string | null;
  size: number;
  /** `stopped`: a large upload that ended with the tab (or its file) and keeps its resume record. */
  state: 'queued' | 'running' | 'committing' | 'done' | 'failed' | 'stopped' | 'cancelled';
  /** `preparing` is the hash pass of a large file, before any byte is sent, or a zip whose folders are being read. */
  phase: 'preparing' | 'sending' | null;
  bytesDone: number;
  lanes: number;
  error?: UploadError;
  errorText?: string;
  /** Something the person should know about a running job, such as a restart after the file changed. */
  note?: string;
  /** Downloads only: how it ended, with the label the panel shows. */
  outcome?: DownloadOutcome;
  /** A zip only: what is not in it. */
  leftOut?: LeftOut[];
  /** Several files (or a folder): how many of them are committed, or are in the zip, of how many. */
  files?: { done: number; total: number };
}

export type Refusal = { ok: false; error: { code: UploadError; text: string } };
export type EnqueueResult = { ok: true; value: string[] } | Refusal;
export type ResumeOutcome =
  { kind: 'Resumed'; resentBytes: number } | { kind: 'Restarted'; reason: 'ChangedSinceLastTime' };
export type ResumeResult = { ok: true; value: ResumeOutcome } | Refusal;

export interface Job {
  id: string;
  file: File | null;
  /** The share the target folder is reached through; null for the person's own folders. */
  shareId: string | null;
  parentId: string;
  name: string;
  size: number;
  lastModified: number;
  small: boolean;
  stagedKey?: string;
  clientKey?: string;
  /** The account that owns the job and its resume record. */
  accountId: string | null;
  /** Kept while a session exists, so a stopped job can be matched with the file the person selects. */
  record?: ResumeRecord;
  /** Set while a selected file continues `record`'s session instead of starting a new one. */
  resuming?: ResumeRecord;
  /** The selection this file came from, while it counts there (a failed file leaves it and gets its own row). */
  group?: Group;
  /** A vault file: already encrypted, sent with the wrapped key and without a modified time. It has no resume record:
   * the same file encrypted again is different bytes. */
  sealed?: { clientMeta: Record<string, unknown>; ended: (end: SealedUploadEnd) => void };
  /** The browser made the file: it leaves no resume record, since nobody can select it again. */
  made?: MadeFiles;
  /** Cancelled while its request was on the wire: whatever comes back, nothing further is sent for it. */
  cancelled?: boolean;
}

/** An upload of files that the browser made (out of a zip, or a zip). */
export interface MadeUpload {
  /** The new content is a version of an existing file: the revision it was made from. For a single file only. */
  baseRevision?: string;
  /** Nothing reads the files any more: they are uploaded or given up, and no row offers to try again. */
  released: () => void;
}

/** Who may still read the files of one `MadeUpload`: its selection, and every file that can be tried again. */
export class MadeFiles {
  private readonly holders = new Set<object>();
  constructor(private readonly upload: MadeUpload) {}

  get baseRevision() {
    return this.upload.baseRevision;
  }

  hold(holder: object): this {
    this.holders.add(holder);
    return this;
  }

  release(holder: object) {
    if (this.holders.delete(holder) && this.holders.size === 0) this.upload.released();
  }
}

/** An encrypted file of the vault, with its encrypted name. */
export interface SealedUpload {
  content: Blob;
  name: string;
  clientMeta: Record<string, unknown>;
  parentId: string;
  /** The share the parent is reached through (a vault shared with the person); none for their own. */
  shareId?: string | null;
}
export type SealedUploadEnd = 'done' | 'cancelled' | UploadError;
export type SealedUploadStarted =
  { ok: true; id: string; ended: Promise<SealedUploadEnd> } | Refusal;

/** A file of a selection, as the contract gives it: `relativePath` for folder uploads (`Top/sub/name.txt`). */
export interface UploadSource {
  file: File;
  relativePath?: string;
}

/** A browser `FileList` (read lazily, item by item), or the files of a drop. */
export type UploadSelection = ArrayLike<File | UploadSource>;

/**
 * Several files enqueued together, shown as one row. Its files are taken from `items` only as the in-flight cap
 * allows, so a 100,000-file selection never has more than `MAX_INFLIGHT_FILES` of them in the queue.
 */
export interface Group {
  id: string;
  row: JobProgress;
  shareId: string | null;
  items: UploadSelection;
  /** The next item to take. */
  next: number;
  /** Folders to create although no file goes into them (an empty folder of a drop), relative to the target. */
  emptyFolders: string[];
  folders: FolderMaker;
  /** Taken and not ended yet. */
  open: number;
  /** Ended without being committed (each with its own row, or all with the selection's error). */
  failed: number;
  cancelled: boolean;
  made?: MadeFiles;
}

export interface BatchInFlight {
  id: string;
  jobs: Job[];
  commitId?: string;
  attempts: number;
}

/** `web.max_selection_files`: a selection above it is refused before anything is queued. */
export const MAX_SELECTION_FILES = 100_000;
/** `web.max_inflight_files`: files taken from selections and not finished (queued, staging, staged, sending). */
export const MAX_INFLIGHT_FILES = 200;
/** Small files staged at once. */
export const STAGE_PARALLEL = 6;
/** Large files in flight at once; each already uses all its lanes. */
export const LARGE_PARALLEL = 1;
export const BATCH_ATTEMPTS = 3;
export const BATCH_RETRY_MS = 1000;

export interface TransferDeps {
  api: Api;
  connect: () => WorkerLike;
  /** Delay unit between attempts to send a batch again; tests set 0. */
  batchRetryMs?: number;
  /** Resume records. Without it no upload can be resumed after the tab closed. */
  resume?: ResumePort;
  /** The token of a visitor's link: the Worker sends through it. */
  link?: string;
  /** The signed-in account, once known: the owner of every resume record. */
  accountId?: () => string | null;
  /** What this browser offers for downloads. Without it `download` cannot run. */
  download?: DownloadEnv;
  /** Room for unpacked and packed files. Without it they are held in memory. */
  scratch?: Scratch;
  /** `web.hash_verify_max_ff_safari`; the default is 2 GiB. */
  hashVerifyMax?: number;
}

export function refuse(code: UploadError, text: string): Refusal {
  return { ok: false, error: { code, text } };
}

export function remove<T>(list: T[], item: T) {
  const at = list.indexOf(item);
  if (at !== -1) list.splice(at, 1);
}
