import { HASH_VERIFY_MAX_FF_SAFARI } from './downloadPlan';
import type { TransferDeps, UploadSource } from './jobs';
import type {
  ArchiveFailure,
  ArchiveMessage,
  DownloadSink,
  FromWorker,
  RemoteZip,
  ZipEntry,
  ZipItem,
} from './protocol';

/** Room for what is unpacked or packed, until it is uploaded. */
export interface Scratch {
  open(): DownloadSink;
  /** The bytes there is room for, or null when the browser does not say. */
  room(): Promise<number | null>;
  drop(sink: DownloadSink): Promise<void>;
}

export type ArchiveResult<T> =
  { ok: true; value: T } | { ok: false; reason: ArchiveFailure; path?: string };
export type ArchiveProgress = (part: number) => void;

/** Files the browser made. `drop` frees their room; until then they can be read. */
export interface Made<T> {
  value: T;
  drop: () => void;
}

export interface Unpacked {
  files: UploadSource[];
  folders: string[];
}

type Answer = Extract<
  FromWorker,
  { type: 'zipListed' | 'unzipped' | 'packed' | 'archiveFailed' | 'archiveProgress' }
>;
type Request<T extends ArchiveMessage['type']> = Omit<
  Extract<ArchiveMessage, { type: T }>,
  'type' | 'job'
>;

interface Open {
  answer: (answer: Answer) => void;
  progress?: ArchiveProgress;
}

const inMemory: Scratch = {
  open: () => ({ kind: 'memory' }),
  room: () => Promise.resolve(HASH_VERIFY_MAX_FF_SAFARI),
  drop: () => Promise.resolve(),
};

const isAnswer = (m: FromWorker): m is Answer =>
  ['zipListed', 'unzipped', 'packed', 'archiveFailed', 'archiveProgress'].includes(m.type);

/** What a dialog asks of the zips. One question at a time; `cancel` ends the one that is open. */
export class Archives {
  private readonly open = new Map<string, Open>();
  private readonly scratch: Scratch;
  private counter = 0;

  constructor(
    { scratch }: Pick<TransferDeps, 'scratch'>,
    private readonly send: (message: ArchiveMessage | { type: 'cancel'; job: string }) => void,
  ) {
    this.scratch = scratch ?? inMemory;
  }

  async list(zip: RemoteZip, signal: AbortSignal): Promise<ArchiveResult<ZipEntry[]>> {
    const answer = await this.ask({ type: 'zipList', job: this.job(), zip }, signal);
    return answer.type === 'zipListed' ? { ok: true, value: answer.entries } : refused(answer);
  }

  /** Unpacks entries, given by their place in the list. */
  async unzip(
    request: Pick<Request<'unzip'>, 'zip' | 'entries' | 'password'>,
    signal: AbortSignal,
    progress?: ArchiveProgress,
  ): Promise<ArchiveResult<Made<Unpacked>>> {
    const sink = this.scratch.open();
    const maxBytes = await this.scratch.room();
    const answer = await this.ask(
      { type: 'unzip', job: this.job(), ...request, sink, maxBytes },
      signal,
      progress,
    );
    if (answer.type !== 'unzipped') {
      this.drop(sink);
      return refused(answer);
    }
    const { file, folders } = answer;
    const files = answer.files.map(({ path, start, size, modified }) => ({
      // Parts of the one private file: nothing is copied into memory.
      file: new File([file.slice(start, start + size)], path.slice(path.lastIndexOf('/') + 1), {
        lastModified: modified,
      }),
      relativePath: path,
    }));
    return { ok: true, value: { value: { files, folders }, drop: () => this.drop(sink) } };
  }

  /** Makes a zip of the items, or a copy of `into` with the items added. */
  async pack(
    request: {
      items: ZipItem[];
      shareId: string | null;
      password: string | null;
      into: RemoteZip | null;
    },
    signal: AbortSignal,
    progress?: ArchiveProgress,
  ): Promise<ArchiveResult<Made<File>>> {
    const sink = this.scratch.open();
    const copy = this.scratch.open();
    const maxBytes = await this.scratch.room();
    const into = request.into && { zip: request.into, copy };
    const answer = await this.ask(
      { type: 'pack', job: this.job(), ...request, into, sink, maxBytes },
      signal,
      progress,
    );
    if (into) this.drop(copy);
    if (answer.type !== 'packed') {
      this.drop(sink);
      return refused(answer);
    }
    return { ok: true, value: { value: answer.file, drop: () => this.drop(sink) } };
  }

  /** True when the message belonged to a zip. */
  receive(m: FromWorker): boolean {
    if (!isAnswer(m)) return false;
    const open = this.open.get(m.job);
    if (m.type !== 'archiveProgress') open?.answer(m);
    else open?.progress?.(m.size === 0 ? 1 : m.bytesDone / m.size);
    return true;
  }

  /** The Worker is gone: no question will be answered. */
  failAll() {
    for (const [job, { answer }] of this.open)
      answer({ type: 'archiveFailed', job, reason: 'Network' });
  }

  private job(): string {
    return `archive-${(this.counter += 1)}`;
  }

  private ask(
    message: ArchiveMessage,
    signal: AbortSignal,
    progress?: ArchiveProgress,
  ): Promise<Answer> {
    const { job } = message;
    return new Promise((resolve) => {
      const cancel = () => {
        this.send({ type: 'cancel', job });
        // The dialog ends now: the Worker may be waiting for the server. It removes what it wrote itself.
        answer({ type: 'archiveFailed', job, reason: 'Cancelled' });
      };
      const answer = (end: Answer) => {
        signal.removeEventListener('abort', cancel);
        this.open.delete(job);
        resolve(end);
      };
      this.open.set(job, { answer, progress });
      if (signal.aborted) {
        answer({ type: 'archiveFailed', job, reason: 'Cancelled' });
        return;
      }
      signal.addEventListener('abort', cancel);
      this.send(message);
    });
  }

  private drop(sink: DownloadSink) {
    this.scratch.drop(sink).catch((cause: unknown) => {
      // It is removed with the old files later.
      console.warn('A private file could not be removed.', cause);
    });
  }
}

function refused(answer: Answer): { ok: false; reason: ArchiveFailure; path?: string } {
  return answer.type === 'archiveFailed'
    ? { ok: false, reason: answer.reason, path: answer.path }
    : { ok: false, reason: 'Network' };
}
