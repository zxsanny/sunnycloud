import type { Calls, FromWorker, Standing, ToWorker } from './protocol';

export interface WorkerLike {
  onmessage: ((event: { data: FromWorker }) => void) | null;
  onerror: ((event: unknown) => void) | null;
  postMessage(message: ToWorker): void;
  terminate(): void;
}

export const startWorker = () =>
  new Worker(new URL('./sheet.worker.ts', import.meta.url), {
    type: 'module',
    name: 'sunnycloud-sheet',
  }) as unknown as WorkerLike;

interface Waiting {
  resolve: (value: never) => void;
  reject: (cause: Error) => void;
}

/** The page's end of the Worker: calls are answered in their order. */
export class Engine {
  private readonly waiting = new Map<number, Waiting>();
  private last = 0;

  constructor(
    private readonly worker: WorkerLike,
    /** Before the call that caused it is answered. */
    private readonly onstanding: (standing: Standing) => void,
    /** The Worker did not start, or its engine gave up. Nothing is answered after it. */
    private readonly onbroken: (cause: unknown) => void,
  ) {
    worker.onmessage = ({ data }) => this.answered(data);
    worker.onerror = (event) => this.onbroken(event);
  }

  call<Name extends keyof Calls>(
    call: Name,
    ...args: Parameters<Calls[Name]>
  ): Promise<ReturnType<Calls[Name]>> {
    this.last += 1;
    const id = this.last;
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject });
      this.worker.postMessage({ id, call, args });
    });
  }

  private answered({ id, value, standing, error, broken }: FromWorker) {
    if (broken) return this.onbroken(new Error(error));
    if (standing) this.onstanding(standing);
    const waiting = this.waiting.get(id);
    this.waiting.delete(id);
    if (error === undefined) waiting?.resolve(value as never);
    else waiting?.reject(new Error(error));
  }

  close() {
    this.worker.onmessage = this.worker.onerror = null;
    this.worker.terminate();
    this.waiting.clear();
  }
}
