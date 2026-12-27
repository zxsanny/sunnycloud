import { type ServerLimits, isTransientError } from '$lib/api';
import {
  UPLOAD_ERROR_TEXT,
  reportFailure,
  uploadErrorOf,
  uploadErrorOfCode,
  uploadErrorText,
  type UploadError,
} from './errors';
import {
  BATCH_ATTEMPTS,
  BATCH_RETRY_MS,
  LARGE_PARALLEL,
  MAX_INFLIGHT_FILES,
  STAGE_PARALLEL,
  refuse,
  remove,
  type BatchInFlight,
  type Job,
  type JobProgress,
  type Refusal,
  type TransferDeps,
  type WorkerLike,
} from './jobs';
import type { BatchEntryResult, Failure, FromWorker, ToWorker } from './protocol';
import { savedSession } from './resume';

/**
 * Routing, queueing and the progress rows of uploads; hashing and every upload request happen in the module Worker.
 * `SelectionQueue` feeds it from selections under the in-flight cap; `TransferService` adds resuming a stopped upload.
 */
export class UploadQueue {
  /** One row per job, in the order they were enqueued. */
  jobs = $state<JobProgress[]>([]);

  // Internal bookkeeping that no template reads, so plain collections (not SvelteMap) are right.
  /* eslint-disable svelte/prefer-svelte-reactivity */
  protected readonly internal = new Map<string, Job>();
  protected readonly rows = new Map<string, JobProgress>();
  protected readonly queuedSmall: Job[] = [];
  protected readonly queuedLarge: Job[] = [];
  protected readonly pending: Job[] = [];
  /** Every job that holds its `File` and has not ended: queued, staging, staged, in a batch or sending. */
  protected readonly holding = new Set<Job>();
  /* eslint-enable svelte/prefer-svelte-reactivity */
  protected staging = 0;
  protected largeActive = 0;
  protected batch: BatchInFlight | null = null;
  protected capHold = false;
  protected counter = 0;
  protected limits: ServerLimits | null = null;
  protected worker: WorkerLike | null = null;
  protected ready: Promise<void> | null = null;

  constructor(protected readonly deps: TransferDeps) {}

  /** The server's limits (read once), or the refusal that ends the call. */
  protected async loadLimits(): Promise<ServerLimits | Refusal> {
    if (this.limits === null) {
      const loaded = await this.deps.api.getServerLimits();
      // The failure itself reached the app-level notices through the API client.
      if (!loaded.ok) return refuse('Failed', UPLOAD_ERROR_TEXT.Failed);
      this.limits = loaded.value;
    }
    if (!this.limits.uploadsEnabled) {
      return refuse(
        'Failed',
        'Uploads are switched off: this server uses a block size the web app does not support.',
      );
    }
    return this.limits;
  }

  protected addRow(job: Job, state: JobProgress['state']) {
    this.internal.set(job.id, job);
    this.jobs.push({
      id: job.id,
      direction: 'upload',
      // Only the vault page can say which file it is.
      name: job.sealed ? 'Encrypted file for the vault' : job.name,
      parentId: job.parentId,
      shareId: job.shareId,
      size: job.size,
      state,
      phase: null,
      bytesDone: 0,
      lanes: 0,
    });
    this.rows.set(job.id, this.jobs[this.jobs.length - 1] as JobProgress);
  }

  /** Queued: nothing is sent. Running: the Worker aborts its requests (a large upload also aborts its session). */
  cancelUpload(id: string) {
    const job = this.internal.get(id);
    const row = this.rows.get(id);
    if (!job || !row) return;
    if (row.state === 'queued') {
      remove(this.queuedSmall, job);
      remove(this.queuedLarge, job);
      this.finish(job, 'cancelled');
    } else if (row.state === 'committing' && this.pending.includes(job)) {
      remove(this.pending, job);
      this.finish(job, 'cancelled');
    } else if (row.state === 'running') {
      // A small file staged before the abort arrives is not committed.
      job.cancelled = true;
      this.send({ type: 'cancel', job: id });
    }
    // A job inside a batch request that is already on the wire finishes with that request.
  }

  /** Into the queue: from here until it ends the job holds its `File` and counts against the in-flight cap. */
  protected enter(job: Job) {
    this.holding.add(job);
    (job.small ? this.queuedSmall : this.queuedLarge).push(job);
  }

  /** A failed job starts again from the beginning: same client key, so a session that is still alive is reused. */
  retryUpload(id: string) {
    const job = this.internal.get(id);
    const row = this.rows.get(id);
    if (!job || !row || row.state !== 'failed' || job.file === null) return;
    row.state = 'queued';
    row.error = undefined;
    row.errorText = undefined;
    row.bytesDone = 0;
    row.phase = null;
    job.resuming = undefined;
    job.cancelled = undefined;
    this.enter(job);
    this.pump();
  }

  /** Removes a finished row from the panel. */
  dismiss(id: string) {
    const row = this.rows.get(id);
    if (!row || ['queued', 'running', 'committing', 'stopped'].includes(row.state)) return;
    this.jobs = this.jobs.filter((r) => r.id !== id);
    this.rows.delete(id);
    this.internal.delete(id);
  }

  protected pump() {
    const limits = this.limits;
    if (limits === null || this.deps.api.upgradeRequired()) return;
    this.take();
    while (
      !this.capHold &&
      this.staging < STAGE_PARALLEL &&
      this.staging + this.pending.length < limits.maxStagedPerAccount
    ) {
      const job = this.queuedSmall.shift();
      if (!job) break;
      this.staging += 1;
      this.setRunning(job);
      this.send({
        type: 'stage',
        job: job.id,
        shareId: job.shareId,
        file: job.file as File,
        stagedKey: job.stagedKey,
      });
    }
    if (this.largeActive < LARGE_PARALLEL) {
      const job = this.queuedLarge.shift();
      if (job) {
        this.largeActive += 1;
        this.setRunning(job);
        const start = {
          job: job.id,
          shareId: job.shareId,
          file: job.file as File,
          parentId: job.parentId,
          name: job.name,
          lanes: limits.lanes,
          clientMtime: job.sealed ? undefined : job.lastModified,
          clientMeta: job.sealed?.clientMeta,
        };
        const saved = job.resuming;
        const { clientKey, made } = job;
        this.send(
          saved
            ? { type: 'resume', ...start, ...savedSession(saved) }
            : { type: 'upload', ...start, clientKey, baseRevision: made?.baseRevision },
        );
      }
    }
    this.flush();
  }

  /** Moves files of waiting selections into the queue while the in-flight cap allows; `SelectionQueue` does it. */
  protected take() {}

  /** True while a waiting selection still has files this queue may take. */
  protected moreToTake(): boolean {
    return false;
  }

  /**
   * Commits what is staged once a batch is full, or once no other small file can be staged before a commit frees
   * room: none is coming, the staging cap holds, or the in-flight cap does. A commit goes to one tree, so the files
   * of another share wait for the next one.
   */
  private flush() {
    const limits = this.limits;
    if (limits === null || this.batch !== null || this.pending.length === 0) return;
    const canStage =
      this.queuedSmall.length > 0 &&
      this.staging + this.pending.length < limits.maxStagedPerAccount;
    const canTake = this.holding.size < MAX_INFLIGHT_FILES && this.moreToTake();
    const moreComing = this.staging > 0 || canStage || canTake;
    if (this.pending.length < limits.batchMaxEntries && moreComing && !this.capHold) return;
    const shareId = this.pending[0]?.shareId ?? null;
    const jobs = this.pending
      .filter((job) => job.shareId === shareId)
      .slice(0, limits.batchMaxEntries);
    for (const job of jobs) remove(this.pending, job);
    this.batch = { id: `batch-${(this.counter += 1)}`, jobs, attempts: 1 };
    this.sendBatch(this.batch);
  }

  private sendBatch(batch: BatchInFlight) {
    this.send({
      type: 'batch',
      batch: batch.id,
      shareId: batch.jobs[0]?.shareId ?? null,
      commitId: batch.commitId,
      entries: batch.jobs.map((job) => ({
        stagedKey: job.stagedKey as string,
        parentId: job.parentId,
        name: job.name,
        clientMtime: job.sealed ? undefined : job.lastModified,
        clientMeta: job.sealed?.clientMeta,
        baseRevision: job.made?.baseRevision,
      })),
    });
  }

  protected send(message: ToWorker) {
    const worker = this.worker ?? this.start();
    // A failed start is logged and fails the active transfers in `start`; this chain only keeps that
    // same rejection from surfacing a second time as unhandled.
    void this.ready?.then(() => worker.postMessage(message)).catch(() => undefined);
  }

  /** Not part of `send`: the Worker's handlers live as long as the page and would keep the first message's `File`. */
  private start(): WorkerLike {
    const worker = this.deps.connect();
    this.worker = worker;
    this.ready = new Promise((resolve, reject) => {
      worker.onmessage = (event) => {
        if (event.data.type === 'ready') {
          const token = this.deps.link;
          if (token !== undefined) worker.postMessage({ type: 'link', token });
          resolve();
        } else if (event.data.type === 'fatal') reject(new Error(event.data.message));
        else this.receive(event.data);
      };
      worker.onerror = () => reject(new Error('The transfer worker failed to start.'));
    });
    this.ready.catch((cause: unknown) => {
      console.error('The transfer worker is not available.', cause);
      this.failAllActive();
    });
    return worker;
  }

  protected receive(m: FromWorker) {
    switch (m.type) {
      case 'staged': {
        const job = this.internal.get(m.job);
        if (!job) break;
        job.stagedKey = m.stagedKey;
        this.staging -= 1;
        if (job.cancelled) {
          this.finish(job, 'cancelled');
          break;
        }
        this.pending.push(job);
        const row = this.rows.get(m.job);
        if (row) row.state = 'committing';
        break;
      }
      case 'stageFailed': {
        const job = this.internal.get(m.job);
        if (!job) break;
        this.staging -= 1;
        if (m.stagedKey) job.stagedKey = m.stagedKey;
        if (job.cancelled) {
          this.finish(job, 'cancelled');
          break;
        }
        const capped = uploadErrorOf(m.failure) === 'StagedCapReached';
        if (capped && (this.pending.length > 0 || this.batch !== null)) {
          // Commit what is staged first, then stage the rest.
          this.capHold = true;
          const row = this.rows.get(m.job);
          if (row) row.state = 'queued';
          this.queuedSmall.unshift(job);
        } else {
          this.fail(job, m.failure);
        }
        break;
      }
      case 'batchDone':
        this.batchDone(m.entries);
        break;
      case 'batchFailed':
        this.batchFailed(m.commitId, m.failure);
        break;
      case 'progress': {
        const row = this.rows.get(m.job);
        if (!row) break;
        row.phase = m.phase;
        row.bytesDone = m.bytesDone;
        row.lanes = m.lanes;
        break;
      }
      case 'done': {
        const job = this.internal.get(m.job);
        const row = this.rows.get(m.job);
        if (!job || !row) break;
        this.largeActive -= 1;
        this.finish(job, 'done');
        break;
      }
      case 'failed': {
        const job = this.internal.get(m.job);
        if (!job) break;
        this.largeActive -= 1;
        if (m.clientKey) job.clientKey = m.clientKey;
        if (job.cancelled) this.finish(job, 'cancelled');
        else this.fail(job, m.failure);
        break;
      }
      case 'cancelled': {
        const job = this.internal.get(m.job);
        if (!job) break;
        if (job.small) this.staging -= 1;
        else this.largeActive -= 1;
        this.finish(job, 'cancelled');
        break;
      }
      case 'ready':
      case 'fatal':
      case 'session':
      case 'resumed':
      case 'downloadProgress':
      case 'downloadDone':
      case 'downloadFailed':
        break;
    }
    this.pump();
  }

  protected batchDone(entries: BatchEntryResult[]) {
    const batch = this.batch;
    if (!batch) return;
    this.endBatch();
    batch.jobs.forEach((job, index) => {
      const entry = entries[index];
      // A staged key is single-use once committed or refused; a retry stages the file again.
      if (entry?.status !== 'committed') job.stagedKey = undefined;
      // A file committed before its selection was cancelled stays committed, and counts so.
      if (entry?.status === 'committed') this.finish(job, 'done');
      else if (job.cancelled) this.finish(job, 'cancelled');
      else
        this.failWith(job, uploadErrorOfCode(entry?.status === 'error' ? entry.code : 'internal'));
    });
  }

  protected batchFailed(commitId: string, failure: Failure) {
    const batch = this.batch;
    if (!batch) return;
    batch.commitId = commitId;
    reportFailure(this.deps.api, failure, batch.jobs[0]?.shareId ?? null);
    if (this.mayResend(batch, failure)) {
      batch.attempts += 1;
      // The same commit ID, so a batch that did commit answers with its stored result and nothing is duplicated.
      const delayMs = (this.deps.batchRetryMs ?? BATCH_RETRY_MS) * Math.min(batch.attempts - 1, 30);
      this.resendLater(batch, failure, delayMs);
      return;
    }
    this.endBatch();
    for (const job of batch.jobs) {
      if (job.cancelled) this.finish(job, 'cancelled');
      else this.fail(job, failure, false);
    }
  }

  protected mayResend(batch: BatchInFlight, failure: Failure): boolean {
    return (
      failure.kind === 'api' && isTransientError(failure.error) && batch.attempts < BATCH_ATTEMPTS
    );
  }

  protected resendLater(batch: BatchInFlight, _failure: Failure, delayMs: number) {
    setTimeout(() => this.resendBatch(batch), delayMs);
  }

  /**
   * The batch in flight ended, however: staging may go on. A `StagedCapReached` hold waits only for this batch; left
   * set after a failed or dropped batch it would stop staging for good.
   */
  private endBatch() {
    this.batch = null;
    this.capHold = false;
  }

  /** A batch whose every file was cancelled meanwhile is not sent again. */
  protected resendBatch(batch: BatchInFlight) {
    if (this.batch !== batch) return;
    if (!batch.jobs.every((job) => job.cancelled)) {
      this.sendBatch(batch);
      return;
    }
    this.endBatch();
    for (const job of batch.jobs) this.finish(job, 'cancelled');
    this.pump();
  }

  protected fail(job: Job, failure: Failure, report = true) {
    if (report) reportFailure(this.deps.api, failure, job.shareId);
    this.failWith(job, uploadErrorOf(failure));
  }

  /** A failed file of a selection gets a row of its own here, with its message and Retry; the file is kept. */
  protected failWith(job: Job, error: UploadError) {
    this.holding.delete(job);
    if (!this.rows.has(job.id)) this.addRow(job, 'failed');
    const row = this.rows.get(job.id) as JobProgress;
    row.state = 'failed';
    row.phase = null;
    row.lanes = 0;
    row.error = error;
    row.errorText = uploadErrorText(error, job.shareId);
    this.settled(job, 'failed');
  }

  /** The Worker did not start: nothing can be sent, so every upload that has not ended fails. */
  protected failAllActive() {
    const active = this.unfinished();
    this.clearQueue();
    for (const job of active) this.failWith(job, 'Failed');
  }

  /** Every upload job that has not ended: those in the queue, and those whose row still waits or runs. */
  protected unfinished(): Job[] {
    const active = [...this.holding];
    for (const row of this.jobs) {
      const job = this.internal.get(row.id);
      const live = ['queued', 'running', 'committing'].includes(row.state);
      if (job && live && !active.includes(job)) active.push(job);
    }
    return active;
  }

  /** Forgets every queued and running job (the Worker is gone); their rows are ended by the caller. */
  protected clearQueue() {
    this.staging = 0;
    this.largeActive = 0;
    this.endBatch();
    this.pending.length = 0;
    this.queuedSmall.length = 0;
    this.queuedLarge.length = 0;
  }

  protected finish(job: Job, state: 'done' | 'cancelled') {
    this.holding.delete(job);
    // The page holds no File after hand-off of a finished job.
    job.file = null;
    const row = this.rows.get(job.id);
    if (row) {
      row.state = state;
      row.phase = null;
      row.lanes = 0;
      if (state === 'done') row.bytesDone = row.size;
    }
    this.settled(job, state);
  }

  /** A job ended; the selection it came from counts it. */
  protected settled(job: Job, state: 'done' | 'failed' | 'cancelled') {
    void job;
    void state;
  }

  private setRunning(job: Job) {
    const row = this.rows.get(job.id);
    if (row) row.state = 'running';
  }

  /** Stops the Worker; tests and hot reload use it. */
  dispose() {
    this.worker?.terminate();
    this.worker = null;
    this.ready = null;
  }
}
