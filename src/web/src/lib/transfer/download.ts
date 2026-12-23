import type { Api } from '$lib/api';
import type { DownloadSink, FromWorker, ToWorker } from './protocol';
import { Ended, saving, VerifiedReader } from './verifiedRead';
import type { WasmApi } from './wasm';

/** A place for verified bytes. Nothing is final until `commit`; `discard` leaves nothing the person could take for good. */
export interface Sink {
  write(block: Uint8Array): Promise<void>;
  /** The bytes are good. Returns the finished file for a sink of this browser, which the page hands to the browser. */
  commit(): Promise<File | null>;
  discard(): Promise<void>;
}

/** A sink that can change what it holds before the commit. */
export interface RewritableSink extends Sink {
  /** Puts `bytes` over a part of one earlier write; the next `write` still goes to the end. */
  rewrite(at: number, bytes: Uint8Array): Promise<void>;
  /** Drops everything from `size` on; the next `write` goes there. */
  truncate(size: number): Promise<void>;
}

export interface DownloadDeps {
  wasm: WasmApi;
  api: Api;
  post: (message: FromWorker) => void;
  openSink: (spec: DownloadSink) => Promise<Sink>;
}

type DownloadMessage = Extract<ToWorker, { type: 'download' }>;

const PROGRESS_EVERY_MS = 100;

/** Calls `report` at most every 100 ms. */
export function throttled(report: (bytesDone: number) => void): (bytesDone: number) => void {
  let last = 0;
  return (bytesDone) => {
    const now = Date.now();
    if (now - last < PROGRESS_EVERY_MS) return;
    last = now;
    report(bytesDone);
  };
}

export async function discard(sink: Pick<Sink, 'discard'>) {
  try {
    await sink.discard();
  } catch (cause) {
    // The browser may refuse to remove the file; the mismatch or failure is still what the page reports.
    console.warn('The partial download could not be removed.', cause);
  }
}

/**
 * The Worker's download logic, apart from the Worker shell so Node can run it. The sink commits only when the file
 * was read to its end and is the one the server has (`VerifiedReader`). Anything else discards everything.
 */
export class DownloadEngine {
  private readonly reader: VerifiedReader;
  private readonly running = new Set<string>();

  constructor(private readonly deps: DownloadDeps) {
    this.reader = new VerifiedReader(deps.wasm, deps.api);
  }

  /** True when the job is one of this engine's. */
  cancel(job: string): boolean {
    return this.running.delete(job);
  }

  /** Never rejects: every end is reported to the page as `downloadDone` or `downloadFailed`. */
  async handle(m: DownloadMessage): Promise<void> {
    const { post } = this.deps;
    this.running.add(m.job);
    let sink: Sink | null = null;
    try {
      const open = await saving(() => this.deps.openSink(m.sink));
      sink = open;
      await this.reader.read(m, {
        write: (block) => open.write(block),
        progress: throttled((bytesDone) =>
          post({ type: 'downloadProgress', job: m.job, bytesDone }),
        ),
        cancelled: () => !this.running.has(m.job),
      });
      if (!this.running.has(m.job)) throw new Ended('Cancelled');
      post({ type: 'downloadProgress', job: m.job, bytesDone: m.size });
      const file = await saving(() => open.commit());
      post({ type: 'downloadDone', job: m.job, file: file ?? undefined });
    } catch (cause) {
      if (sink !== null) await discard(sink);
      if (!(cause instanceof Ended))
        console.error('The download engine hit an unexpected error.', cause);
      const reason = cause instanceof Ended ? cause.reason : 'Network';
      post({ type: 'downloadFailed', job: m.job, reason });
    } finally {
      this.running.delete(m.job);
    }
  }
}
