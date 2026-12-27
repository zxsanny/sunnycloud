import type { SocketLike } from '$lib/realtime';
import {
  encodeConfirmed,
  encodeHello,
  encodePong,
  encodeRefused,
  encodeSaved,
  encodeSaveFailed,
  encodeState,
  type SaveTrouble,
} from '../frames';
import type { Contents } from './contents';
import { Broken } from './engine';

/** `trouble`: why it was not stored. */
export type Stored =
  | { ok: true; revisionId: string; conflictCopy: boolean }
  | { ok: false; trouble: Exclude<SaveTrouble, 'Loss'> };

export interface RoomOptions {
  contents: Contents;
  /** The file as it was read, and the revision it was read from. */
  original: Uint8Array;
  revisionId: string;
  mayEdit: boolean;
  /** Stores the file as the next revision after `baseRevision`. */
  store: (file: Uint8Array, baseRevision: string, signal: AbortSignal) => Promise<Stored>;
  /** Whether there are edits that are not stored. */
  onunsaved?: (unsaved: boolean) => void;
  /** Tests wait for less. */
  times?: Partial<typeof TIMES>;
}

/** As the server's rooms do it (`live_edit.md`, "Saving"). */
const TIMES = { quiet: 5_000, longest: 60_000, retry: 30_000 };

/** Times that the engine is started before the file is taken for one it cannot open. */
const STARTS = 3;

const CONNECTING = 0;
const OPEN = 1;
const CLOSED = 3;

/**
 * The room of a file that the server cannot read: a file of a vault. It is on the page, for the one person there, and
 * speaks the messages of the server's rooms, so the editors are the same for every file. Nothing leaves it but the whole
 * file, to `store`, which encrypts it.
 */
export class Room {
  private readonly id = crypto.randomUUID();
  private readonly times: typeof TIMES;
  private opened: Promise<void>;
  /** How often the engine did not start. */
  private failures = 0;
  /** Questions to the contents, one after the other. */
  private queue: Promise<unknown>;
  private seat: Seat | null = null;
  private revisionId: string;
  private last: Uint8Array;
  private readonly ending = new AbortController();

  /** Counts the edits made. */
  private edits = 0;
  /** When the first edit was made that is not stored. */
  private unsavedSince: number | null = null;
  private saving = false;
  /** A save was asked for that has to wait: for the one under way, or for an edit that is on its way here. */
  private hurry = false;
  /** A conflict copy was made that the page has not heard of. */
  private copied = false;
  private trouble: SaveTrouble | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly options: RoomOptions) {
    this.times = { ...TIMES, ...options.times };
    this.revisionId = options.revisionId;
    this.last = options.original;
    this.opened = options.contents.open();
    this.queue = this.opened.catch((cause: unknown) => {
      console.warn('The file cannot be edited here.', cause);
    });
  }

  /** In place of a connection to the server; the newest one counts. */
  readonly enter = (): SocketLike => {
    const seat = new Seat((message) => this.receive(seat, message));
    this.seat = seat;
    queueMicrotask(() => {
      const { contents, mayEdit } = this.options;
      seat.open();
      seat.say(encodeHello(this.id, mayEdit, contents.form));
    });
    return seat;
  };

  /** The file with every edit; when that cannot be written, as it was stored last (`current` is false). */
  async file(): Promise<{ content: Uint8Array; current: boolean }> {
    if (this.edits === 0) return { content: this.last, current: true };
    try {
      return { content: await this.inTurn(() => this.options.contents.file()), current: true };
    } catch (cause) {
      console.warn('The file with the last edits could not be written.', cause);
      return { content: this.last, current: this.unsavedSince === null };
    }
  }

  /** Stores what is not stored, now. */
  readonly save = () => {
    this.hurry = true;
    void this.inTurn(() => Promise.resolve()).then(() => this.store());
  };

  /** Nothing is stored after this. */
  end() {
    this.ending.abort();
    clearTimeout(this.timer);
    this.seat?.close();
    this.options.contents.close();
  }

  private inTurn<T>(work: () => Promise<T>): Promise<T> {
    const done = this.queue.then(work);
    this.queue = done.catch(() => undefined);
    return done;
  }

  private receive(seat: Seat, message: Uint8Array) {
    // The page may use the memory again.
    const bytes = message.slice();
    switch (bytes[0]) {
      case 0x01:
        void this.join(seat, bytes.subarray(17));
        break;
      case 0x02:
        void this.edit(seat, new DataView(bytes.buffer).getUint32(1, true), bytes.subarray(5));
        break;
      case 0x04:
        this.save();
        break;
      case 0x05:
        seat.say(encodePong());
        break;
    }
  }

  private async join(seat: Seat, known: Uint8Array) {
    try {
      await this.opened;
    } catch (cause) {
      this.failures += 1;
      if (!(cause instanceof Broken) || this.failures >= STARTS) return seat.shut(4415);
      // The engine did not load or stopped. The page comes back after a while.
      this.opened = this.options.contents.open();
      this.opened.catch(() => undefined);
      return seat.shut(1011);
    }
    await this.inTurn(() => {
      seat.say(encodeState(this.options.contents.state(known)));
      if (this.unsavedSince === null) this.saySaved();
      else if (this.trouble !== null) seat.say(encodeSaveFailed(this.trouble));
      return Promise.resolve();
    });
  }

  private async edit(seat: Seat, seq: number, update: Uint8Array) {
    if (!this.options.mayEdit) return;
    try {
      const refused = await this.inTurn(async () => {
        const why = await this.options.contents.edit(update);
        if (why === null) this.edits += 1;
        return why;
      });
      if (refused !== null) return seat.say(encodeRefused(seq, refused));
      this.unsaved(this.unsavedSince ?? Date.now());
      seat.say(encodeConfirmed(seq));
      if (this.hurry) return void this.store();
      const longest = (this.unsavedSince ?? 0) + this.times.longest - Date.now();
      this.saveIn(Math.max(0, Math.min(this.times.quiet, longest)));
    } catch (cause) {
      console.error('The room of the file broke.', cause);
      seat.shut(1002);
    }
  }

  private saveIn(ms: number) {
    clearTimeout(this.timer);
    if (!this.ending.signal.aborted) this.timer = setTimeout(() => void this.store(), ms);
  }

  private unsaved(since: number | null) {
    this.unsavedSince = since;
    this.options.onunsaved?.(since !== null);
  }

  private saySaved() {
    if (this.seat?.say(encodeSaved(this.revisionId, this.copied))) this.copied = false;
  }

  private async store() {
    const { aborted } = this.ending.signal;
    if (this.saving || aborted || this.unsavedSince === null) return;
    clearTimeout(this.timer);
    this.saving = true;
    this.hurry = false;
    this.trouble = await this.written();
    this.saving = false;
    if (this.ending.signal.aborted) return;
    if (this.trouble !== null) {
      this.hurry = false;
      this.seat?.say(encodeSaveFailed(this.trouble));
      // The same content would be refused again: the next edit or `Save` tries it.
      if (this.trouble !== 'Loss') this.saveIn(this.times.retry);
    } else if (this.unsavedSince === null) this.saySaved();
    else this.saveIn(this.hurry ? 0 : this.times.quiet);
  }

  /** Null when the file is stored with every edit made until now. */
  private async written(): Promise<SaveTrouble | null> {
    let file: Uint8Array;
    let edits = 0;
    try {
      file = await this.inTurn(() => {
        edits = this.edits;
        return this.options.contents.file();
      });
    } catch (cause) {
      console.warn('The file was not written.', cause);
      return cause instanceof Broken ? 'Other' : 'Loss';
    }
    const started = Date.now();
    let stored: Stored;
    try {
      stored = await this.options.store(file, this.revisionId, this.ending.signal);
    } catch (cause) {
      console.error('The file was not stored.', cause);
      return 'Other';
    }
    if (!stored.ok) return stored.trouble;
    this.revisionId = stored.revisionId;
    this.copied ||= stored.conflictCopy;
    this.last = file;
    this.unsaved(edits === this.edits ? null : started);
    return null;
  }
}

/** The page's end of a connection that goes nowhere. */
class Seat implements SocketLike {
  binaryType = 'arraybuffer';
  readyState = CONNECTING;
  onopen: SocketLike['onopen'] = null;
  onmessage: SocketLike['onmessage'] = null;
  onclose: SocketLike['onclose'] = null;
  onerror: SocketLike['onerror'] = null;

  constructor(private readonly receive: (message: Uint8Array) => void) {}

  open() {
    if (this.readyState !== CONNECTING) return;
    this.readyState = OPEN;
    this.onopen?.({});
  }

  /** Whether the page has it. */
  say(frame: Uint8Array): boolean {
    if (this.readyState !== OPEN) return false;
    this.onmessage?.({ data: frame.buffer });
    return true;
  }

  shut(code: number) {
    if (this.readyState === CLOSED) return;
    this.readyState = CLOSED;
    this.onclose?.({ code });
  }

  send(message: Uint8Array) {
    if (this.readyState === OPEN) this.receive(message);
  }

  close() {
    this.readyState = CLOSED;
  }
}
