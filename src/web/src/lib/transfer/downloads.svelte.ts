import { contentUrl, revisionContentUrl } from '$lib/files';
import { treeOf, type ApiError, type ContentRoute, type NodeView } from '$lib/api';
import {
  HASH_VERIFY_MAX_FF_SAFARI,
  chooseStrategy,
  type DownloadOutcome,
  type DownloadTarget,
  type DownloadEnv,
  type Strategy,
} from './downloadPlan';
import { DOWNLOAD_FAILURE_TEXT, PARTLY_TEXT, VERIFIED_TEXT, unverifiedText } from './errors';
import type { JobProgress } from './jobs';
import type { DownloadFailure, DownloadSink, FromWorker, ToWorker } from './protocol';
import { SelectionQueue } from './selections.svelte';
import { OPFS_PREFIX } from './sinks';
import { downloadFailureOf } from './verifiedRead';
import { zipItemOf } from './zipSource';
import { safeName } from './zipNames';

const MADE_FILE_KEPT_MS = 10 * 60_000;

/** What a download needs before it starts: the file's name, size, the server's file hash and where its bytes are. */
interface Source {
  name: string;
  size: number;
  /** The server's file hash (roll-up of the block hashes), or null when the API gives none. */
  hash: string | null;
  /** The ranged routes the Worker reads; null when there is no hash to check against. */
  route: ContentRoute | null;
  /** The plain URL for the browser's own download. */
  url: string;
}

type Answer = Extract<FromWorker, { type: 'downloadDone' | 'downloadFailed' }>;

const failed = (reason: DownloadFailure): DownloadOutcome => ({ kind: 'Failed', reason });
const failureOfApi = (error: ApiError) => failed(downloadFailureOf(error));
const privateFile = () => ({ kind: 'opfs', name: `${OPFS_PREFIX}${crypto.randomUUID()}` }) as const;

/** The folder's own name, or the day for several items. */
function zipNameOf(items: NodeView[]): string {
  const [only] = items;
  if (items.length === 1 && only) return `${safeName(only.name)}.zip`;
  const now = new Date();
  const two = (value: number) => String(value).padStart(2, '0');
  return `sunnycloud ${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}.zip`;
}

/**
 * Downloads (contract transfer_service.md): the strategy by browser and size, the verified read in the Worker, and the
 * labelled outcome in the same panel rows as uploads.
 */
export class DownloadQueue extends SelectionQueue {
  // Plain map: no template reads it.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private readonly downloadAnswers = new Map<string, (answer: Answer) => void>();

  /** One file as it is; a folder, or several items, as one zip. All of them come from one folder. */
  downloadItems(items: NodeView[], shareId: string | null): Promise<DownloadOutcome> {
    const [only] = items;
    return items.length === 1 && only?.kind === 'file'
      ? this.download({ nodeId: only.node_id, shareId })
      : this.downloadZip(items, shareId);
  }

  /** Gives a file that the browser made to its download manager, and calls `drop` when it has long been read. */
  saveMade(file: File, drop: () => void) {
    this.deps.download?.saveFile(file, safeName(file.name));
    // The browser does not say when it has the file.
    setTimeout(drop, MADE_FILE_KEPT_MS);
  }

  /** Stops a running download; nothing of it is kept. */
  cancelDownload(id: string) {
    const answer = this.downloadAnswers.get(id);
    if (answer === undefined) return;
    this.send({ type: 'cancel', job: id });
    // The row ends now: the Worker may be waiting for the server.
    answer({ type: 'downloadFailed', job: id, reason: 'Cancelled' });
    this.downloadAnswers.delete(id);
  }

  /** Never rejects. Every call ends with a row in the panel that carries the outcome. */
  async download(target: DownloadTarget): Promise<DownloadOutcome> {
    const row = this.addDownloadRow();
    const env = this.deps.download;
    if (env === undefined) {
      console.error('Downloads are not set up: the browser capabilities were not provided.');
      return this.end(row, failed('SaveFailed'));
    }
    const source = await this.resolve(target);
    if ('kind' in source) return this.end(row, source);
    row.name = source.name;
    row.size = source.size;
    const strategy = await this.strategyFor(env, source);
    switch (strategy.kind) {
      case 'native':
        env.saveFile(source.url, source.name);
        return this.end(row, {
          kind: 'SavedUnverified',
          reason: strategy.reason,
          serverHash: source.hash,
        });
      case 'picker':
        return this.end(row, await this.saveWithPicker(env, row, source));
      case 'opfs':
        return this.end(row, await this.verify(row, source, privateFile(), env));
    }
  }

  private async strategyFor(env: DownloadEnv, source: Source): Promise<Strategy> {
    if (source.hash === null || source.route === null) {
      return { kind: 'native', reason: 'NoServerHash' };
    }
    const strategy = chooseStrategy(
      env,
      source.size,
      this.deps.hashVerifyMax ?? HASH_VERIFY_MAX_FF_SAFARI,
    );
    if (strategy.kind !== 'opfs') return strategy;
    const free = await env.freeStorage();
    return free !== null && free < source.size
      ? { kind: 'native', reason: 'NotEnoughBrowserStorage' }
      : strategy;
  }

  private async saveWithPicker(
    env: DownloadEnv,
    row: JobProgress,
    source: Source,
  ): Promise<DownloadOutcome> {
    const chosen = await this.pick(env, source.name);
    return chosen.kind === 'Failed' ? chosen : this.verify(row, source, chosen, env);
  }

  private async pick(env: DownloadEnv, name: string) {
    try {
      const handle = await (env.pickFile as NonNullable<DownloadEnv['pickFile']>)(name);
      return { kind: 'picker', handle } as const;
    } catch (cause) {
      if (cause instanceof DOMException && cause.name === 'AbortError')
        return { kind: 'Failed', reason: 'Cancelled' } as const;
      console.error('The save dialog could not be opened.', cause);
      return { kind: 'Failed', reason: 'SaveFailed' } as const;
    }
  }

  private async downloadZip(items: NodeView[], shareId: string | null): Promise<DownloadOutcome> {
    const row = this.addDownloadRow();
    row.name = zipNameOf(items);
    row.phase = 'preparing';
    const env = this.deps.download;
    if (env === undefined) {
      console.error('Downloads are not set up: the browser capabilities were not provided.');
      return this.end(row, failed('SaveFailed'));
    }
    let sink: DownloadSink;
    let maxBytes: number | null = null;
    if (env.pickFile) {
      // Before any request: the browser opens the dialog only right after the click.
      const chosen = await this.pick(env, row.name);
      if (chosen.kind === 'Failed') return this.end(row, chosen);
      sink = chosen;
    } else {
      maxBytes = this.deps.hashVerifyMax ?? HASH_VERIFY_MAX_FF_SAFARI;
      sink = env.opfsVerified() ? privateFile() : { kind: 'memory' };
    }
    const answer = await this.ask(row, {
      type: 'zip',
      job: row.id,
      shareId,
      items: items.map(zipItemOf),
      sink,
      maxBytes,
    });
    if (answer.leftOut?.length) row.leftOut = answer.leftOut;
    if (answer.type === 'downloadFailed') return this.end(row, failed(answer.reason));
    if (answer.file !== undefined) env.saveFile(answer.file, row.name);
    return this.end(row, { kind: row.leftOut ? 'SavedPartly' : 'VerifiedSaved' });
  }

  /** The Worker's one answer to the row's job. */
  private ask(row: JobProgress, message: ToWorker): Promise<Answer> {
    return new Promise<Answer>((resolve) => {
      this.downloadAnswers.set(row.id, resolve);
      this.send(message);
    });
  }

  /** The Worker reads, hashes and writes; the outcome is `VerifiedSaved` only after the hashes matched. */
  private async verify(
    row: JobProgress,
    source: Source,
    sink: DownloadSink,
    env: DownloadEnv,
  ): Promise<DownloadOutcome> {
    row.state = 'running';
    const answer = await this.ask(row, {
      type: 'download',
      job: row.id,
      source: source.route as ContentRoute,
      size: source.size,
      hash: source.hash as string,
      sink,
    });
    if (answer.type === 'downloadFailed') return failed(answer.reason);
    if (sink.kind === 'opfs') {
      if (answer.file === undefined) return failed('SaveFailed');
      env.saveFile(answer.file, source.name);
    }
    return { kind: 'VerifiedSaved' };
  }

  private async resolve(target: DownloadTarget): Promise<Source | DownloadOutcome> {
    const { api } = this.deps;
    if ('shareToken' in target) {
      const share = await api.getPublicShare(target.shareToken);
      if (!share.ok) return failureOfApi(share.error);
      // Only the page of a download link starts a download.
      if ('bytes_left' in share.value) return { kind: 'Failed', reason: 'NotFound' };
      return {
        name: share.value.name,
        size: share.value.size,
        hash: share.value.content_hash,
        route: { kind: 'share', id: target.shareToken },
        url: `/api/v1/public-shares/${encodeURIComponent(target.shareToken)}/content`,
      };
    }
    const shareId = target.shareId ?? null;
    const tree = treeOf(api, shareId);
    const node = await tree.getNode(target.nodeId);
    if (!node.ok) return failureOfApi(node.error);
    if (node.value.kind !== 'file' || node.value.state !== 'live') return failed('NotFound');
    const name = node.value.name;
    if (target.revisionId === undefined) {
      return {
        name,
        size: node.value.size ?? 0,
        hash: node.value.content_hash ?? null,
        route: { kind: 'node', id: target.nodeId, shareId },
        url: contentUrl(target.nodeId, shareId),
      };
    }
    const revision = await tree.getRevision(target.revisionId);
    if (!revision.ok) return failureOfApi(revision.error);
    if (revision.value.node_id !== target.nodeId) return failed('NotFound');
    return {
      name,
      size: revision.value.size,
      hash: revision.value.content_hash,
      route: { kind: 'revision', id: target.revisionId, shareId },
      url: revisionContentUrl(target.revisionId, shareId),
    };
  }

  private addDownloadRow(): JobProgress {
    const id = `dn-${(this.counter += 1)}`;
    this.jobs.push({
      id,
      direction: 'download',
      name: 'Download',
      parentId: '',
      size: 0,
      state: 'running',
      phase: null,
      bytesDone: 0,
      lanes: 0,
    });
    return this.jobs[this.jobs.length - 1] as JobProgress;
  }

  private end(row: JobProgress, outcome: DownloadOutcome): DownloadOutcome {
    row.outcome = outcome;
    row.phase = null;
    this.downloadAnswers.delete(row.id);
    if (outcome.kind === 'Failed') {
      row.state = outcome.reason === 'Cancelled' ? 'cancelled' : 'failed';
      row.errorText = DOWNLOAD_FAILURE_TEXT[outcome.reason];
    } else {
      row.state = 'done';
      row.bytesDone = row.size;
      row.note = this.noteOf(outcome);
    }
    return outcome;
  }

  private noteOf(outcome: Exclude<DownloadOutcome, { kind: 'Failed' }>): string {
    switch (outcome.kind) {
      case 'VerifiedSaved':
        return VERIFIED_TEXT;
      case 'SavedPartly':
        return PARTLY_TEXT;
      case 'SavedUnverified':
        return unverifiedText(outcome.reason, this.deps.hashVerifyMax ?? HASH_VERIFY_MAX_FF_SAFARI);
    }
  }

  protected override receive(m: FromWorker) {
    if (m.type === 'zipProgress') {
      const row = this.jobs.find((r) => r.id === m.job);
      if (row?.state === 'running') {
        const { bytesDone, size, files } = m;
        Object.assign(row, { bytesDone, size, files, phase: 'sending' });
      }
      return;
    }
    if (m.type === 'downloadProgress') {
      const row = this.jobs.find((r) => r.id === m.job);
      if (row) row.bytesDone = m.bytesDone;
      return;
    }
    if (m.type === 'downloadDone' || m.type === 'downloadFailed') {
      this.downloadAnswers.get(m.job)?.(m);
      this.downloadAnswers.delete(m.job);
      return;
    }
    super.receive(m);
  }

  /** The page is going away and takes its Worker with it: a download that is running ends as not finished. */
  protected failDownloads() {
    for (const [id, answer] of [...this.downloadAnswers]) {
      answer({ type: 'downloadFailed', job: id, reason: 'Network' });
    }
    this.downloadAnswers.clear();
  }

  protected override failAllActive() {
    this.failDownloads();
    super.failAllActive();
  }
}
