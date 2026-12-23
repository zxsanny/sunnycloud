import type { Answer, Args, CallName, FromVault, Request, VaultFailure } from './protocol';

/** The few members of a Worker the client uses; Node tests give it an in-process engine instead. */
export interface VaultWorkerLike {
  postMessage(message: Request): void;
  onmessage: ((event: { data: FromVault }) => void) | null;
  onerror: ((event: unknown) => void) | null;
  terminate(): void;
}

export type VaultResult<T> = { ok: true; value: T } | { ok: false; failure: VaultFailure };

type Settle = (result: VaultResult<unknown>) => void;

const LOCKED: VaultResult<never> = { ok: false, failure: { code: 'Closed' } };

/** The page's side of the vault Worker. `end` is the lock: the Worker goes, and with it every key. */
export class VaultClient {
  private worker: VaultWorkerLike | null = null;
  private ready: Promise<boolean> = Promise.resolve(false);
  private readonly waiting = new Map<number, Settle>();
  private readonly progress = new Map<string, (bytesDone: number) => void>();
  private nextId = 0;

  constructor(private readonly connect: () => VaultWorkerLike) {}

  /** Asks the Worker, which starts with the first call. A call that the lock cut off is answered `Closed`. */
  async call<N extends CallName>(call: N, args: Args<N>): Promise<VaultResult<Answer<N>>> {
    const worker = this.worker ?? this.start();
    const started = await this.ready;
    if (this.worker !== worker) return LOCKED;
    if (!started) {
      this.end();
      return { ok: false, failure: { code: 'WorkerFailed' } };
    }
    return new Promise((resolve) => {
      const id = (this.nextId += 1);
      this.waiting.set(id, resolve as Settle);
      worker.postMessage({ id, call, args } as Request);
    });
  }

  /** `encryptFile`, `decryptFile` and `zipFile` report how far they are under the `job` of their arguments. */
  async callWithProgress<N extends 'encryptFile' | 'decryptFile' | 'zipFile'>(
    call: N,
    args: Args<N>,
    onProgress: (bytesDone: number) => void,
  ): Promise<VaultResult<Answer<N>>> {
    this.progress.set(args.job, onProgress);
    try {
      return await this.call(call, args);
    } finally {
      this.progress.delete(args.job);
    }
  }

  /** Ends the Worker at once, whatever it is doing. */
  end() {
    this.worker?.terminate();
    this.worker = null;
    const cutOff = [...this.waiting.values()];
    this.waiting.clear();
    this.progress.clear();
    for (const settle of cutOff) settle(LOCKED);
  }

  private start(): VaultWorkerLike {
    const worker = this.connect();
    this.worker = worker;
    this.ready = new Promise((resolve) => {
      worker.onmessage = ({ data }) => {
        if (data.type === 'ready') resolve(true);
        else if (data.type === 'fatal') resolve(false);
        else if (data.type === 'progress') this.progress.get(data.job)?.(data.bytesDone);
        else {
          this.waiting.get(data.id)?.(data);
          this.waiting.delete(data.id);
        }
      };
      worker.onerror = () => resolve(false);
    });
    return worker;
  }
}
