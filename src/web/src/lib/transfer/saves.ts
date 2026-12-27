import { isTransientError } from '$lib/api';
import {
  reportFailure,
  uploadErrorOf,
  uploadErrorOfCode,
  uploadErrorText,
  type UploadError,
} from './errors';
import { BATCH_ATTEMPTS, BATCH_RETRY_MS, refuse, type Refusal, type TransferDeps } from './jobs';
import type { Failure, FromWorker, ToWorker } from './protocol';

/**
 * The file an edit is written back to. `baseRevision` names the file itself and the content the edit started from;
 * without it a new file is made, which never replaces one that has the name already.
 */
export interface SaveTarget {
  /** The share that gives access to the file; null for the person's own. */
  shareId: string | null;
  parentId: string;
  name: string;
  baseRevision?: string;
  /** Of an encrypted file: what its reader needs besides the key (a vault file's wrapped key). */
  clientMeta?: Record<string, unknown>;
  /** Stops the save as long as the server has not been asked to commit it. */
  signal?: AbortSignal;
}

/**
 * `conflictCopy`: the file had changed since `baseRevision`, or its name was taken, and one of the two contents now
 * has a conflict-copy name.
 */
export type SaveResult =
  { ok: true; value: { nodeId: string; revisionId: string; conflictCopy: boolean } } | Refusal;

interface Save extends SaveTarget {
  stagedKey?: string;
  commitId?: string;
  attempts: number;
  answer: (result: SaveResult) => void;
}

// "The upload failed" would be an odd answer to Save; the other texts read well for both.
const refusal = (error: UploadError, { shareId }: SaveTarget) =>
  refuse(
    error,
    error === 'Failed' ? 'The server did not accept the change.' : uploadErrorText(error, shareId),
  );

/**
 * Saves of edited files with a base revision: on the small-file path of an upload (stage, then a batch of one), or in
 * blocks when the file is above its limit. They have no row in the transfer panel; the editor waits for the answer.
 */
export class Saves {
  private readonly open = new Map<string, Save>();
  private counter = 0;

  constructor(
    private readonly deps: TransferDeps,
    private readonly send: (message: ToWorker) => void,
  ) {}

  /** `lanes`: how many connections a file above the small-file limit may use; null for a smaller one. */
  start(content: Blob, target: SaveTarget, lanes: number | null): Promise<SaveResult> {
    const id = `save-${(this.counter += 1)}`;
    return new Promise((answer) => {
      this.open.set(id, { ...target, attempts: 1, answer });
      const { shareId, parentId, name, baseRevision, clientMeta, signal } = target;
      signal?.addEventListener('abort', () => {
        if (this.open.has(id)) this.send({ type: 'cancel', job: id });
      });
      if (lanes === null) return this.send({ type: 'stage', job: id, shareId, file: content });
      const file = new File([content], name);
      this.send({
        type: 'upload',
        ...{ job: id, shareId, file, parentId, name, lanes, clientMeta, baseRevision },
      });
    });
  }

  /** True when the message belonged to a save. */
  receive(m: FromWorker): boolean {
    const id = 'job' in m ? m.job : 'batch' in m ? m.batch : undefined;
    const save = id === undefined ? undefined : this.open.get(id);
    if (id === undefined || save === undefined) return false;
    switch (m.type) {
      case 'staged':
        save.stagedKey = m.stagedKey;
        if (save.signal?.aborted) this.end(id, save, refusal('Failed', save));
        else this.commit(id, save);
        break;
      case 'cancelled':
        this.end(id, save, refusal('Failed', save));
        break;
      case 'stageFailed':
        this.fail(id, save, m.failure);
        break;
      case 'batchDone': {
        const entry = m.entries[0];
        if (entry?.status !== 'committed') {
          this.end(id, save, refusal(uploadErrorOfCode(entry?.code ?? 'internal'), save));
          break;
        }
        const { nodeId, revisionId, conflictCopy } = entry;
        this.end(id, save, {
          ok: true,
          value: { nodeId, revisionId, conflictCopy: conflictCopy !== undefined },
        });
        break;
      }
      case 'done': {
        const { nodeId, revisionId, conflictCopy } = m;
        this.end(id, save, {
          ok: true,
          value: { nodeId: nodeId ?? '', revisionId, conflictCopy },
        });
        break;
      }
      case 'failed':
        this.fail(id, save, m.failure);
        break;
      case 'batchFailed':
        save.commitId = m.commitId;
        this.retryOrFail(id, save, m.failure);
        break;
    }
    return true;
  }

  /** The Worker is gone: no save that waits for it will be answered. */
  failAll() {
    for (const [id, save] of this.open) this.end(id, save, refusal('Network', save));
  }

  private commit(id: string, save: Save) {
    this.send({
      type: 'batch',
      batch: id,
      shareId: save.shareId,
      commitId: save.commitId,
      entries: [
        {
          stagedKey: save.stagedKey as string,
          parentId: save.parentId,
          name: save.name,
          baseRevision: save.baseRevision,
          clientMeta: save.clientMeta,
        },
      ],
    });
  }

  private retryOrFail(id: string, save: Save, failure: Failure) {
    const transient = failure.kind === 'api' && isTransientError(failure.error);
    if (!transient || save.attempts >= BATCH_ATTEMPTS) {
      this.fail(id, save, failure);
      return;
    }
    save.attempts += 1;
    // The same commit ID, so a save that did commit answers with its stored result.
    setTimeout(
      () => {
        if (this.open.get(id) === save) this.commit(id, save);
      },
      (this.deps.batchRetryMs ?? BATCH_RETRY_MS) * (save.attempts - 1),
    );
  }

  private fail(id: string, save: Save, failure: Failure) {
    reportFailure(this.deps.api, failure, save.shareId);
    this.end(id, save, refusal(uploadErrorOf(failure), save));
  }

  private end(id: string, save: Save, result: SaveResult) {
    this.open.delete(id);
    save.answer(result);
  }
}
