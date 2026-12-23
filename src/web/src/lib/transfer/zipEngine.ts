import { treeOf, type Api, type NodeView } from '$lib/api';
import { discard, throttled, type RewritableSink } from './download';
import type {
  DownloadFailure,
  DownloadSink,
  FromWorker,
  LeftOut,
  LeftOutReason,
  ToWorker,
  ZipItem,
} from './protocol';
import { downloadFailureOf, Ended, saving, VerifiedReader } from './verifiedRead';
import type { WasmApi } from './wasm';
import { StreamedZip } from './zip';
import { FolderNames, fitsZip, safeName } from './zipNames';

const PAGE_SIZE = 200;
/** Waits before a request that found no server is made again; after the last one the zip is given up. */
const RETRY_AFTER_MS = [1000, 4000, 10_000];
/** What is about one item and leaves only that one out; any other failure ends the whole zip. */
const LEAVES_OUT: readonly DownloadFailure[] = [
  'HoldersOffline',
  'HashMismatch',
  'Forbidden',
  'NotFound',
];

export interface ZipDeps {
  wasm: WasmApi;
  api: Api;
  post: (message: FromWorker) => void;
  openSink: (spec: DownloadSink) => Promise<RewritableSink>;
  sleep?: (ms: number) => Promise<void>;
}

type ZipMessage = Extract<ToWorker, { type: 'zip' }>;
type Found = { path: string; item: ZipItem };

/** The part of a node the zip needs, as plain data: the page's own nodes are proxies, which no Worker can be sent. */
export function zipItemOf(node: NodeView): ZipItem {
  const modified = Date.parse(node.client_mtime ?? node.updated_at);
  return {
    id: node.node_id,
    kind: node.kind === 'folder' ? 'folder' : 'file',
    name: node.name,
    size: node.size ?? 0,
    hash: node.content_hash ?? null,
    revision: node.current_revision ?? null,
    modified: Number.isNaN(modified) ? 0 : modified,
    vault: node.vault === true,
  };
}

/**
 * Puts files and whole folders into one zip, file by file as the bytes arrive. A file stays in it only when it is the
 * one the server has; one that cannot be read is left out and named. The folders are read to their end first, so the
 * page knows the size, and one that is too large for this browser is refused before anything is downloaded.
 */
export class ZipEngine {
  private readonly reader: VerifiedReader;
  private readonly running = new Set<string>();

  constructor(private readonly deps: ZipDeps) {
    this.reader = new VerifiedReader(deps.wasm, deps.api);
  }

  /** True when the job is one of this engine's. */
  cancel(job: string): boolean {
    return this.running.delete(job);
  }

  /** Never rejects: every end is reported to the page as `downloadDone` or `downloadFailed`. */
  async handle(m: ZipMessage): Promise<void> {
    const { post } = this.deps;
    const leftOut: LeftOut[] = [];
    this.running.add(m.job);
    let sink: RewritableSink | null = null;
    try {
      sink = await saving(() => this.deps.openSink(m.sink));
      const zip = new StreamedZip(sink);
      const file = await this.fill(m, zip, leftOut);
      post({ type: 'downloadDone', job: m.job, file: file ?? undefined, leftOut });
    } catch (cause) {
      if (sink !== null) await discard(sink);
      if (!(cause instanceof Ended)) console.error('The zip hit an unexpected error.', cause);
      const reason = cause instanceof Ended ? cause.reason : 'Network';
      post({ type: 'downloadFailed', job: m.job, reason, leftOut });
    } finally {
      this.running.delete(m.job);
    }
  }

  private async fill(m: ZipMessage, zip: StreamedZip, leftOut: LeftOut[]): Promise<File | null> {
    const found = await this.look(m, leftOut);
    const files = found.filter(({ item }) => item.kind === 'file');
    let size = files.reduce((sum, { item }) => sum + item.size, 0);
    if (m.maxBytes !== null && size > m.maxBytes) throw new Ended('TooLarge');
    let total = files.length;
    let done = 0;
    let bytes = 0;
    const tell = (within = 0) =>
      this.deps.post({
        type: 'zipProgress',
        job: m.job,
        bytesDone: bytes + within,
        size,
        files: { done, total },
      });
    tell();
    for (const { path, item } of found) {
      if (item.kind === 'folder') {
        await saving(() => zip.addFolder(path, new Date(item.modified)));
        continue;
      }
      const reason = await this.addFile(m, zip, path, item, throttled(tell));
      if (reason === null) {
        done += 1;
        bytes += item.size;
      } else {
        leftOut.push({ path, reason });
        total -= 1;
        size -= item.size;
      }
      tell();
    }
    if (leftOut.length > 0 && done === 0) throw new Ended('NothingSaved');
    if (!this.running.has(m.job)) throw new Ended('Cancelled');
    return saving(() => zip.finish());
  }

  /** Every folder and file below what was chosen, a folder before what is in it. */
  private async look(m: ZipMessage, leftOut: LeftOut[]): Promise<Found[]> {
    const found: Found[] = [];
    const take = (items: ZipItem[], parent: string) => {
      const names = new FolderNames();
      const folders: Found[] = [];
      for (const item of items) {
        const path = parent + names.free(safeName(item.name), item.kind);
        if (item.vault) leftOut.push({ path, reason: 'Vault' });
        else if (!fitsZip(path)) leftOut.push({ path, reason: 'PathTooLong' });
        else if (item.kind === 'folder') folders.push({ path, item });
        else found.push({ path, item });
      }
      return folders;
    };
    const folders = take(m.items, '').reverse();
    for (let folder = folders.pop(); folder !== undefined; folder = folders.pop()) {
      const { path, item } = folder;
      const children = await this.leaveOutOr(() => this.children(m, item.id));
      if (typeof children === 'string') {
        leftOut.push({ path, reason: children });
        continue;
      }
      found.push(folder);
      folders.push(...take(children, `${path}/`).reverse());
    }
    return found;
  }

  private async children(m: ZipMessage, id: string): Promise<ZipItem[]> {
    const items: ZipItem[] = [];
    let after: string | null = null;
    do {
      const from: string | null = after;
      const page = await this.retried(m, async () => {
        const answer = await treeOf(this.deps.api, m.shareId).getNodeChildren(id, from, PAGE_SIZE);
        if (!answer.ok) throw new Ended(downloadFailureOf(answer.error));
        return answer.value;
      });
      items.push(...page.items.filter((node) => node.state === 'live').map(zipItemOf));
      after = page.next ?? null;
    } while (after !== null);
    return items;
  }

  /** Null when the file is in the zip, or why it is not. */
  private async addFile(
    m: ZipMessage,
    zip: StreamedZip,
    path: string,
    { revision, hash, size, modified }: ZipItem,
    progress: (bytesDone: number) => void,
  ): Promise<LeftOutReason | null> {
    // Without them there is nothing to check the bytes against.
    if (revision === null || hash === null) return 'HashMismatch';
    // The revision that was listed: a file that changes meanwhile still gives the bytes its size and hash are of.
    const source = { kind: 'revision', id: revision, shareId: m.shareId } as const;
    const cancelled = () => !this.running.has(m.job);
    const failed = await this.leaveOutOr(() =>
      this.retried(m, () =>
        saving(() =>
          zip.addStream(path, size, new Date(modified), (write) =>
            this.reader.read({ source, size, hash }, { write, progress, cancelled }),
          ),
        ),
      ),
    );
    return failed ?? null;
  }

  private async leaveOutOr<T>(work: () => Promise<T>): Promise<T | LeftOutReason> {
    try {
      return await work();
    } catch (cause) {
      if (cause instanceof Ended && LEAVES_OUT.includes(cause.reason))
        return cause.reason as LeftOutReason;
      throw cause;
    }
  }

  /** A lost connection is worth a few more tries: a zip of many files takes long, and nothing of it can be resumed. */
  private async retried<T>(m: ZipMessage, work: () => Promise<T>): Promise<T> {
    for (const wait of [...RETRY_AFTER_MS, null]) {
      if (!this.running.has(m.job)) break;
      try {
        return await work();
      } catch (cause) {
        if (!(cause instanceof Ended) || cause.reason !== 'Network' || wait === null) throw cause;
      }
      await (this.deps.sleep ?? pause)(wait);
    }
    throw new Ended('Cancelled');
  }
}

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
