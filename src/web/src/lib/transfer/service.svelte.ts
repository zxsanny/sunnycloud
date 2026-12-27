import { treeOf } from '$lib/api';
import {
  CHANGED_SINCE_LAST_TIME_TEXT,
  STOPPED_TEXT,
  UPLOAD_ERROR_TEXT,
  uploadErrorOf,
  uploadErrorText,
} from './errors';
import {
  refuse,
  remove,
  type Job,
  type ResumeResult,
  type SealedUpload,
  type SealedUploadEnd,
  type SealedUploadStarted,
} from './jobs';
import type { FromWorker } from './protocol';
import { DownloadQueue } from './downloads.svelte';
import { Archives } from './archives';
import { Saves, type SaveResult, type SaveTarget } from './saves';
import { matchesRecord } from './resume';

/**
 * The one facade pages use (contract transfer_service.md): the upload queue, downloads, and the resume of a large
 * upload that stopped because its tab closed or its file changed.
 */
export class TransferService extends DownloadQueue {
  // Plain map: no template reads it.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private readonly resumeAnswers = new Map<string, (result: ResumeResult) => void>();
  private readonly saves = new Saves(this.deps, (message) => this.send(message));
  /** Opens zips and makes them; what comes out of it is uploaded like any other file. */
  readonly archives = new Archives(this.deps, (message) => this.send(message));

  /** Writes an edited file back as a new revision; resolves once the server committed or refused it. */
  async saveFile(content: Blob, target: SaveTarget): Promise<SaveResult> {
    const limits = await this.loadLimits();
    if ('ok' in limits) return limits;
    if (content.size > limits.smallFileMax) {
      return refuse('SizeTooLarge', 'The text is too large to save from the browser (over 2 MB).');
    }
    return this.saves.start(content, target);
  }

  /**
   * Sends a file that the vault page has encrypted. Its row goes when the upload ends, however that was: the vault page
   * tells the person, and trying again means encrypting the file again.
   */
  async uploadSealed(file: SealedUpload): Promise<SealedUploadStarted> {
    const limits = await this.loadLimits();
    if ('ok' in limits) return limits;
    const { content, name, parentId, clientMeta, shareId = null } = file;
    const id = `up-${(this.counter += 1)}`;
    const ended = new Promise<SealedUploadEnd>((resolve) => {
      const job: Job = {
        id,
        file: new File([content], name),
        parentId,
        name,
        size: content.size,
        lastModified: 0,
        small: content.size <= limits.smallFileMax,
        accountId: this.deps.accountId?.() ?? null,
        shareId,
        sealed: { clientMeta, ended: resolve },
      };
      this.addRow(job, 'queued');
      this.enter(job);
      this.pump();
    });
    return { ok: true, id, ended: ended.finally(() => this.dismiss(id)) };
  }

  protected override settled(job: Job, state: 'done' | 'failed' | 'cancelled') {
    super.settled(job, state);
    job.sealed?.ended(state === 'failed' ? (this.rows.get(job.id)?.error ?? 'Failed') : state);
  }

  /**
   * Continues a stopped upload with the file the person selected. The same file (name, size and modified time of the
   * record) sends only the blocks the server lacks; any difference ends the old session and uploads from the start.
   * Resolves once the session was read, not when the upload ends.
   */
  async resumeUpload(file: File, id: string): Promise<ResumeResult> {
    const job = this.internal.get(id);
    const row = this.rows.get(id);
    const record = job?.record;
    if (!job || !row || row.state !== 'stopped' || !record) {
      return refuse('Failed', UPLOAD_ERROR_TEXT.Failed);
    }
    const limits = await this.loadLimits();
    if ('ok' in limits) return limits;
    row.error = undefined;
    row.errorText = undefined;
    row.state = 'queued';
    if (!matchesRecord(file, record)) {
      await this.discard(job);
      Object.assign(job, {
        file,
        name: file.name,
        size: file.size,
        lastModified: file.lastModified,
        small: file.size <= limits.smallFileMax,
        clientKey: undefined,
        resuming: undefined,
      });
      Object.assign(row, {
        name: file.name,
        size: file.size,
        bytesDone: 0,
        note: CHANGED_SINCE_LAST_TIME_TEXT,
      });
      this.enter(job);
      this.pump();
      return { ok: true, value: { kind: 'Restarted', reason: 'ChangedSinceLastTime' } };
    }
    job.file = file;
    job.resuming = record;
    row.note = undefined;
    return new Promise((resolve) => {
      this.resumeAnswers.set(id, resolve);
      this.enter(job);
      this.pump();
    });
  }

  /**
   * Continues every stopped upload whose own file is among `files`, and gives the names of the rest: `changed` when a
   * stopped upload has the name of the file but not its size or date. Such a file is not sent: it can be another file
   * of that name, and the upload may go to a folder that other people see. `resumeUpload` takes it for a row.
   */
  resumeSame(files: File[]): { changed: string[]; unknown: string[] } {
    const open = this.jobs.filter((row) => row.state === 'stopped');
    const rest: string[] = [];
    for (const file of files) {
      const at = open.findIndex((row) => {
        const record = this.internal.get(row.id)?.record;
        return record !== undefined && matchesRecord(file, record);
      });
      const [row] = at === -1 ? [] : open.splice(at, 1);
      // The row shows what came of it: its progress, or the error that ended it.
      if (row) void this.resumeUpload(file, row.id);
      else rest.push(file.name);
    }
    const stopped = open.map((row) => row.name);
    return {
      changed: rest.filter((name) => stopped.includes(name)),
      unknown: rest.filter((name) => !stopped.includes(name)),
    };
  }

  /** Lists this account's resume records as stopped rows; the Files page calls it once the account is known. */
  async loadStopped(): Promise<void> {
    const accountId = this.deps.accountId?.() ?? null;
    if (this.deps.resume === undefined || accountId === null) return;
    const records = await this.deps.resume.list(accountId);
    // Rows of another account that signed in earlier in this tab are not this account's to see.
    this.jobs = this.jobs.filter((row) => {
      const foreign = row.state === 'stopped' && this.internal.get(row.id)?.accountId !== accountId;
      if (foreign) {
        this.rows.delete(row.id);
        this.internal.delete(row.id);
      }
      return !foreign;
    });
    const held = [...this.internal.values()].map((job) => job.clientKey);
    for (const record of records) {
      if (held.includes(record.clientKey)) continue;
      const job: Job = {
        id: `up-${(this.counter += 1)}`,
        file: null,
        shareId: record.shareId,
        parentId: record.parentId,
        name: record.fileName,
        size: record.size,
        lastModified: record.lastModified,
        small: false,
        clientKey: record.clientKey,
        accountId,
        record,
      };
      this.addRow(job, 'stopped');
      this.stop(job, STOPPED_TEXT.PageHidden);
    }
  }

  /**
   * The page is going away or is frozen and its Worker will not survive: every unfinished job ends. A large upload
   * with a session stops and keeps its resume record; the rest fail and can be retried.
   */
  suspend() {
    this.failDownloads();
    this.saves.failAll();
    this.archives.failAll();
    this.dispose();
    const active = this.unfinished();
    this.clearQueue();
    this.dropIntake('Network');
    for (const job of active) {
      if (job.record) this.stop(job, STOPPED_TEXT.PageHidden);
      else this.failWith(job, 'Network');
      this.resumeAnswer(job.id, refuse('Network', UPLOAD_ERROR_TEXT.Network));
    }
  }

  /**
   * An upload with a resume record that will not continue (stopped, or re-selected and still queued) ends its server
   * session too, and a pending `resumeUpload` call is answered.
   */
  override cancelUpload(id: string) {
    const job = this.internal.get(id);
    const row = this.rows.get(id);
    if (job?.record && row && (row.state === 'stopped' || row.state === 'queued')) {
      remove(this.queuedLarge, job);
      void this.discard(job);
      this.resumeAnswer(id, refuse('Failed', UPLOAD_ERROR_TEXT.Failed));
      this.finish(job, 'cancelled');
      return;
    }
    super.cancelUpload(id);
  }

  /** A failed large upload that is dismissed will not be retried: its record and session go. */
  override dismiss(id: string) {
    const job = this.internal.get(id);
    if (job?.record && this.rows.get(id)?.state === 'failed') void this.discard(job);
    super.dismiss(id);
  }

  protected override failAllActive() {
    this.saves.failAll();
    this.archives.failAll();
    super.failAllActive();
    // A Worker that did not start drops every later message: the next transfer or save gets a new one.
    this.dispose();
  }

  protected override receive(m: FromWorker) {
    if (this.saves.receive(m) || this.archives.receive(m)) return;
    const job = 'job' in m ? this.internal.get(m.job) : undefined;
    switch (m.type) {
      case 'session':
        if (!job || job.sealed || job.made) return;
        job.clientKey = m.clientKey;
        job.record = {
          fileName: job.name,
          size: job.size,
          lastModified: job.lastModified,
          sessionId: m.sessionId,
          clientKey: m.clientKey,
          blocklist: m.blocklist,
          parentId: job.parentId,
          shareId: job.shareId,
        };
        if (job.accountId !== null) void this.deps.resume?.put(job.accountId, job.record);
        return;
      case 'resumed':
        this.resumeAnswer(m.job, {
          ok: true,
          value: { kind: 'Resumed', resentBytes: m.resentBytes },
        });
        return;
      case 'done':
        if (job) {
          this.forget(job);
          this.resumeAnswer(m.job, { ok: true, value: { kind: 'Resumed', resentBytes: 0 } });
        }
        break;
      case 'cancelled':
        if (job && !job.small) {
          this.forget(job);
          this.resumeAnswer(m.job, refuse('Failed', UPLOAD_ERROR_TEXT.Failed));
        }
        break;
      case 'failed':
        super.receive(m);
        if (job) this.largeFailed(job, m);
        return;
    }
    super.receive(m);
  }

  /**
   * After the queue marked a large upload failed: a file that cannot be read or has changed keeps its record and the
   * row stops; a session the server no longer has loses its record, so Retry uploads the file again from the start.
   */
  private largeFailed(job: Job, m: Extract<FromWorker, { type: 'failed' }>) {
    const error = uploadErrorOf(m.failure);
    this.resumeAnswer(job.id, refuse(error, uploadErrorText(error, job.shareId)));
    if ((error === 'FileUnreadable' || error === 'FileChanged') && job.record) {
      this.stop(job, STOPPED_TEXT[error]);
    } else if (error === 'UploadSessionGone') {
      this.forget(job);
      job.clientKey = undefined;
    }
  }

  /** The row waits for the person to select the file again; the record stays. */
  private stop(job: Job, text: string) {
    const row = this.rows.get(job.id);
    if (!row) return;
    row.state = 'stopped';
    row.phase = null;
    row.lanes = 0;
    row.error = undefined;
    row.errorText = text;
    job.resuming = undefined;
    job.file = null;
    this.holding.delete(job);
  }

  private resumeAnswer(id: string, result: ResumeResult) {
    this.resumeAnswers.get(id)?.(result);
    this.resumeAnswers.delete(id);
  }

  /** Removes the resume record: the upload committed, was cancelled, or its session is gone. */
  private forget(job: Job) {
    const record = job.record;
    job.record = undefined;
    if (record && job.accountId !== null)
      void this.deps.resume?.remove(job.accountId, record.clientKey);
  }

  /** Ends the server session of a stopped upload that will not continue (best effort: the server expires it). */
  private async discard(job: Job) {
    const record = job.record;
    if (!record) return;
    this.forget(job);
    const result = await treeOf(this.deps.api, record.shareId).deleteUpload(record.sessionId);
    if (!result.ok) {
      console.warn(
        'The upload session could not be aborted; the server will expire it.',
        result.error.code,
      );
    }
  }
}
