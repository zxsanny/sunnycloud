import * as Y from 'yjs';
import { Broken, Refused, type RoomEngine } from './engine';

/** The file of a room and everything made of it since: what the server keeps for a file it can read. */
export interface Contents {
  /** The byte in `Hello`. */
  readonly form: number;
  /** Rejects for a file that cannot be edited here. */
  open(): Promise<void>;
  /** The payload of `State` for a copy that has seen `known`. */
  state(known: Uint8Array): Uint8Array;
  /** Null when the edit was made, else the word of `Refused`. */
  edit(update: Uint8Array): Promise<string | null>;
  /** The whole file. Rejects when it would lose something. */
  file(): Promise<Uint8Array>;
  close(): void;
}

const EMPTY = new Uint8Array();

function joined(parts: Uint8Array[]): Uint8Array {
  const all = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let at = 0;
  for (const part of parts) {
    all.set(part, at);
    at += part.length;
  }
  return all;
}

/** Each part behind its length. */
const framed = (parts: Uint8Array[]) =>
  joined(
    parts.flatMap((part) => {
      const length = new Uint8Array(4);
      new DataView(length.buffer).setUint32(0, part.length, true);
      return [length, part];
    }),
  );

const DAY_MS = 86_400_000;
/** Excel's number of 1 January 1970. */
const FIRST_OF_1970 = 25_569;

/** `live_edit.md`, "A workbook". */
export class SheetContents implements Contents {
  readonly form = 4;
  private readonly log: Uint8Array[] = [];
  private readonly now = FIRST_OF_1970 + Date.now() / DAY_MS;

  constructor(
    private readonly original: Uint8Array,
    private readonly engine: RoomEngine,
  ) {}

  async open() {
    await this.engine.ask('openSheet', { state: this.state(EMPTY) });
  }

  state(known: Uint8Array): Uint8Array {
    const seen =
      known.length === 8
        ? Number(new DataView(known.buffer, known.byteOffset, 8).getBigUint64(0, true))
        : null;
    const head = new DataView(new ArrayBuffer(16));
    head.setBigUint64(0, BigInt(seen ?? 0), true);
    head.setFloat64(8, this.now, true);
    const file = seen === null ? this.original : EMPTY;
    return joined([new Uint8Array(head.buffer), framed([file, ...this.log.slice(seen ?? 0)])]);
  }

  async edit(update: Uint8Array): Promise<string | null> {
    try {
      this.log.push(await this.engine.ask('editSheet', { edit: update }));
      return null;
    } catch (cause) {
      if (cause instanceof Refused) return cause.message;
      if (!(cause instanceof Broken)) throw cause;
      console.error('An edit ended the spreadsheet engine.', cause);
      await this.open();
      return 'impossible: the spreadsheet engine could not make it';
    }
  }

  async file(): Promise<Uint8Array> {
    try {
      return await this.engine.ask('saveSheet', {});
    } catch (cause) {
      if (cause instanceof Broken) await this.open();
      throw cause;
    }
  }

  close() {
    this.engine.close();
  }
}

/** `live_edit.md`, "A Word document". */
export class WordContents implements Contents {
  readonly form = 8;
  private shared: Uint8Array = EMPTY;
  /** Edits that `shared` does not have. */
  private since: Uint8Array[] = [];

  constructor(
    private readonly original: Uint8Array,
    private readonly engine: RoomEngine,
  ) {}

  async open() {
    this.shared = await this.engine.ask('openWord', { file: this.original });
  }

  state(known: Uint8Array): Uint8Array {
    return framed([known.length === 0 ? this.original : EMPTY, this.shared, ...this.since]);
  }

  edit(update: Uint8Array): Promise<null> {
    // It stands on the memory of the frame it came in.
    this.since.push(update.slice());
    return Promise.resolve(null);
  }

  file(): Promise<Uint8Array> {
    if (this.since.length > 0) this.shared = Y.mergeUpdates([this.shared, ...this.since]);
    this.since = [];
    return this.engine.ask('saveWord', { file: this.original, state: this.shared });
  }

  close() {
    this.engine.close();
  }
}
