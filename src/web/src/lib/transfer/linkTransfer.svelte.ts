import { linkApi } from '$lib/api';
import { uploadErrorOf } from './errors';
import type { BatchInFlight, Job, TransferDeps } from './jobs';
import type { Failure } from './protocol';
import { TransferService } from './service.svelte';

/** Between two tries of an upload that waits: 2 s, doubled up to a minute. */
const WAIT_MS = 2_000;
const WAIT_MAX_MS = 60_000;
const LOCKED_TEXT = 'Waiting for the password.';

export interface LinkDeps extends Omit<TransferDeps, 'accountId' | 'link' | 'download'> {
  token: string;
  /** Whose resume records these are (`recordOwnerOf`); null where the browser cannot tell: nothing is resumed then. */
  recordOwner: string | null;
  /** The server no longer knows the link: it was revoked, or its time is over. */
  onended: () => void;
  /** The password of the link has to be entered again. */
  onlocked: () => void;
  /** Factor on the waits between tries; tests set 0. */
  waitMs?: number;
}

/**
 * The key of a link's resume records: a digest, so the visitor's browser stores nothing that opens the link. Null
 * without WebCrypto (a page that is not served over HTTPS).
 */
export async function recordOwnerOf(token: string): Promise<string | null> {
  const subtle = globalThis.crypto?.subtle as SubtleCrypto | undefined;
  if (subtle === undefined) return null;
  const digest = new Uint8Array(await subtle.digest('SHA-256', new TextEncoder().encode(token)));
  return `link:${Array.from(digest, (byte) => byte.toString(16).padStart(2, '0')).join('')}`;
}

/** What a waiting upload says, or null for a failure that waiting does not cure. */
function waitTextOf(failure: Failure): string | null {
  if (failure.kind === 'local') {
    return failure.reason === 'BlockRetriesExhausted'
      ? 'The connection is not steady. Trying again soon.'
      : null;
  }
  const { kind, code, status } = failure.error;
  if (kind === 'network') return 'No connection. It continues by itself.';
  if (code === 'session_cap_exceeded' || code === 'staged_cap_reached' || status === 429) {
    return 'Waiting for a free place. Others are sending files too.';
  }
  return status !== null && status >= 500 && status !== 507
    ? 'The server does not answer properly. Trying again soon.'
    : null;
}

function isLocked(failure: Failure): boolean {
  return failure.kind === 'api' && failure.error.code === 'password_required';
}

/** The uploads of a visitor: the same queue and engine, sending through the link, and patient where a visitor is. */
export class LinkTransfer extends TransferService {
  // Plain collections: no template reads them.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private readonly tries = new Map<string, number>();
  private readonly restarted = new WeakSet<Job>();
  private readonly locked: (() => void)[] = [];
  /** The wait each upload is in; one that entered the queue another way since is no longer waited for. */
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private readonly waits = new Map<string, symbol>();
  private ended = false;

  constructor(private readonly link: LinkDeps) {
    super({
      ...link,
      api: linkApi(link.api, link.token),
      link: link.token,
      accountId: () => link.recordOwner,
    });
  }

  /** One row per file, so each shows how it ends. Answers with the sentence of a refusal that stopped all of them. */
  async sendFiles(files: File[]): Promise<string | null> {
    for (const file of files) {
      // A file that was picked again continues where it stopped; the names of the others come back.
      const { changed, unknown } = this.resumeSame([file]);
      if (changed.length + unknown.length === 0) continue;
      const queued = await this.enqueueUpload([file], '');
      if (!queued.ok) return queued.error.text;
    }
    return null;
  }

  protected override fail(job: Job, failure: Failure, report = true) {
    if (this.ended) return;
    if (failure.kind === 'api' && failure.error.kind === 'http') {
      const { code } = failure.error;
      if (code === 'not_found') {
        this.close();
        return;
      }
      if (code === 'password_required') {
        this.locked.push(this.hold(job, LOCKED_TEXT, false));
        this.link.onlocked();
        return;
      }
    }
    // A finished upload whose answer was lost looks gone: a start with the same key says which of the two it is.
    if (uploadErrorOf(failure) === 'UploadSessionGone' && !this.restarted.has(job)) {
      this.restarted.add(job);
      this.wait(job, null, true);
      return;
    }
    const text = waitTextOf(failure);
    if (text === null) super.fail(job, failure, report);
    else this.wait(job, text, false, failure);
  }

  /**
   * Only a repeat with the same commit id is sure not to save a file twice: any answer may follow one that was lost. So a
   * batch is kept through everything that waiting or the password cures.
   */
  protected override mayResend(_batch: BatchInFlight, failure: Failure): boolean {
    return !this.ended && (isLocked(failure) || waitTextOf(failure) !== null);
  }

  protected override resendLater(batch: BatchInFlight, failure: Failure, delayMs: number) {
    const locked = isLocked(failure);
    this.noteBatch(batch, locked ? LOCKED_TEXT : (waitTextOf(failure) ?? undefined));
    if (locked) {
      this.locked.push(() => this.resendBatch(batch));
      this.link.onlocked();
      return;
    }
    super.resendLater(batch, failure, Math.max(delayMs, this.askedMs(failure)));
  }

  protected override resendBatch(batch: BatchInFlight) {
    this.noteBatch(batch, undefined);
    super.resendBatch(batch);
  }

  private noteBatch(batch: BatchInFlight, text: string | undefined) {
    for (const job of batch.jobs) {
      const row = this.rows.get(job.id);
      if (row !== undefined) row.note = text;
    }
  }

  protected override enter(job: Job) {
    this.waits.delete(job.id);
    super.enter(job);
  }

  /** The password was entered: what waited for it goes on. */
  unlocked() {
    for (const goOn of this.locked.splice(0)) goOn();
  }

  private wait(job: Job, text: string | null, fresh: boolean, failure?: Failure) {
    const goOn = this.hold(job, text, fresh);
    const tries = this.tries.get(job.id) ?? 0;
    this.tries.set(job.id, tries + 1);
    const delay = Math.min(WAIT_MAX_MS, WAIT_MS * 2 ** tries) * (this.link.waitMs ?? 1);
    setTimeout(goOn, fresh ? 0 : Math.max(delay, this.askedMs(failure)));
  }

  /** The wait the server asked for. */
  private askedMs(failure?: Failure): number {
    const seconds = failure?.kind === 'api' ? (failure.error.retryAfterSeconds ?? 0) : 0;
    return seconds * 1000 * (this.link.waitMs ?? 1);
  }

  /** The row stays and says why it waits. The answer lets the upload go on from what the server already has. */
  private hold(job: Job, text: string | null, fresh: boolean): () => void {
    this.holding.delete(job);
    const row = this.rows.get(job.id);
    if (row !== undefined) {
      row.state = 'queued';
      row.phase = null;
      row.lanes = 0;
      row.note = text ?? undefined;
    }
    const clientKey = job.clientKey;
    const wait = Symbol(job.id);
    this.waits.set(job.id, wait);
    return () => {
      // Cancelled, stopped with the page, or sent again by the visitor while it waited.
      if (this.waits.get(job.id) !== wait || row?.state !== 'queued' || job.file === null) return;
      row.note = undefined;
      job.clientKey = clientKey;
      job.resuming = fresh ? undefined : job.record;
      this.enter(job);
      this.pump();
    };
  }

  /** Nothing more can be sent: every upload stops, and the browser forgets them. */
  private close() {
    this.ended = true;
    this.suspend();
    const { resume, recordOwner } = this.link;
    if (resume !== undefined && recordOwner !== null) {
      void resume
        .list(recordOwner)
        .then((records) =>
          Promise.all(records.map((record) => resume.remove(recordOwner, record.clientKey))),
        );
    }
    this.link.onended();
  }
}
