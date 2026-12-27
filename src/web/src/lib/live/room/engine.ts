import type { CallName, Calls, FromWorker, ToWorker } from './protocol';

export interface RoomWorker {
  onmessage: ((event: { data: FromWorker }) => void) | null;
  onerror: ((event: unknown) => void) | null;
  postMessage(message: ToWorker): void;
  terminate(): void;
}

export const startRoomWorker = () =>
  new Worker(new URL('./room.worker.ts', import.meta.url), {
    type: 'module',
    name: 'sunnycloud-room',
  }) as unknown as RoomWorker;

/** The engine did not do it, and nothing changed. The message is its reason. */
export class Refused extends Error {}
/** The engine is gone. The next question gets a new one, which has to open the file again. */
export class Broken extends Error {}

interface Waiting {
  resolve: (value: never) => void;
  reject: (cause: Error) => void;
}

export class RoomEngine {
  private worker: RoomWorker | null = null;
  private readonly waiting = new Map<number, Waiting>();
  private last = 0;

  constructor(private readonly start: () => RoomWorker = startRoomWorker) {}

  ask<Name extends CallName>(
    call: Name,
    args: Calls[Name]['args'],
  ): Promise<Calls[Name]['result']> {
    const worker = (this.worker ??= this.connect());
    this.last += 1;
    const id = this.last;
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject });
      worker.postMessage({ id, call, args } as ToWorker);
    });
  }

  close() {
    this.worker?.terminate();
    this.worker = null;
    this.waiting.clear();
  }

  private connect(): RoomWorker {
    const worker = this.start();
    worker.onmessage = ({ data }) => {
      const waiting = this.waiting.get(data.id);
      this.waiting.delete(data.id);
      if ('value' in data) waiting?.resolve(data.value as never);
      else if (data.broken) {
        waiting?.reject(new Broken(data.refused));
        this.broke();
      } else waiting?.reject(new Refused(data.refused));
    };
    worker.onerror = () => this.broke();
    return worker;
  }

  private broke() {
    const left = [...this.waiting.values()];
    this.close();
    for (const { reject } of left) reject(new Broken('the engine stopped'));
  }
}
