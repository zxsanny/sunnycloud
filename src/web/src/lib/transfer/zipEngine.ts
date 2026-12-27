import type { Api } from '$lib/api';
import { discard, throttled, type RewritableSink } from './download';
import type {
  DownloadSink,
  FromWorker,
  LeftOut,
  LeftOutReason,
  ToWorker,
  ZipItem,
} from './protocol';
import { Ended, saving, VerifiedReader } from './verifiedRead';
import type { WasmApi } from './wasm';
import { StreamedZip } from './zip';
import { ZipSource } from './zipSource';

export interface ZipDeps {
  wasm: WasmApi;
  api: Api;
  post: (message: FromWorker) => void;
  openSink: (spec: DownloadSink) => Promise<RewritableSink>;
  sleep?: (ms: number) => Promise<void>;
}

type ZipMessage = Extract<ToWorker, { type: 'zip' }>;

/**
 * Puts files and whole folders into one zip, file by file as the bytes arrive. A file stays in it only when it is the
 * one the server has; one that cannot be read is left out and named. The folders are read to their end first, so the
 * page knows the size, and one that is too large for this browser is refused before anything is downloaded.
 */
export class ZipEngine extends ZipSource {
  private readonly reader: VerifiedReader;

  constructor(private readonly deps: ZipDeps) {
    super(deps);
    this.reader = new VerifiedReader(deps.wasm, deps.api);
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
}
