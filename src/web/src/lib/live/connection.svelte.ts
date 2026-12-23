import { SvelteMap } from 'svelte/reactivity';
import type { NodeView } from '$lib/api';
import { backoffDelay, type SocketLike } from '$lib/realtime';
import type { SaveResult, SaveTarget } from '$lib/transfer';
import {
  decode,
  encodeCursor,
  encodeEdit,
  encodeJoin,
  encodePing,
  encodeSave,
  type SaveTrouble,
  type ServerFrame,
} from './frames';

/** Why the file is not open any more, for good. */
export type LiveEnd =
  | 'Gone'
  | 'NotText'
  | 'Full'
  /** The page and the server disagree about a message. */
  | 'Failed'
  /** Edits left over from an ended room could not be stored beside the file. */
  | 'NotStored';

/** The frames that are the copy's business. */
export type ContentFrame = Extract<
  ServerFrame,
  { type: 'state' | 'changed' | 'confirmed' | 'refused' }
>;

export interface LivePerson {
  name: string;
  /** Opaque here; the editor reads it. */
  cursor: Uint8Array | null;
}

export interface LiveOptions {
  node: NodeView;
  shareId: string | null;
  /** Stores a file the way an upload does (ADR-005). */
  store: (content: Blob, target: SaveTarget) => Promise<SaveResult>;
  /** One request over REST when the socket is refused again and again: a 401 takes the app to sign-in. */
  checkSession: () => Promise<unknown>;
  onsaved?: () => void;
  socket?: (url: string) => SocketLike;
}

const OPEN = 1;
/** Of one edit. The server closes the socket on a message over 2.5 MiB. */
export const MOST_BYTES = 2.4 * 1024 * 1024;
const PING_MS = 30_000;
/** Nothing at all this long after a Ping means a dead socket. */
const ANSWER_MS = 10_000;
/** The file itself, of 10 MiB at most, may come over a slow line, and everything else waits behind it. */
const STATE_MS = 300_000;
/** Cursor moves in this time go out as one. */
const CURSOR_MS = 80;
const REFUSALS_BEFORE_CHECK = 3;

export function liveUrl(nodeId: string, shareId: string | null): string {
  const { protocol, host } = globalThis.location;
  const share = shareId === null ? '' : `received-shares/${encodeURIComponent(shareId)}/`;
  const scheme = protocol === 'https:' ? 'wss' : 'ws';
  return `${scheme}://${host}/api/v1/${share}nodes/${encodeURIComponent(nodeId)}/live`;
}

/**
 * The connection to a file that several people edit at once (contract `live_edit.md`, ADR-025). The page holds a copy of
 * the file and edits that; the server puts everyone's edits together and saves the file. An edit counts as kept once the
 * server confirmed it: until then the copy holds it and sends it again after a lost connection. What the copy is, a
 * subclass knows.
 */
export abstract class LiveConnection {
  online = $state(false);
  /** The first connection failed, so there is nothing to show yet. */
  unreachable = $state(false);
  ended = $state<LiveEnd | null>(null);
  mayEdit = $state(false);
  /** Something confirmed is not in the file yet; the server saves it by itself. */
  unsaved = $state(false);
  trouble = $state<SaveTrouble | null>(null);
  /** The file had changed outside, so there is a conflict copy now. */
  copied = $state(false);
  readonly people = new SvelteMap<number, LivePerson>();
  /** Edits the server has not confirmed. */
  abstract readonly waiting: number;
  /** Something is being typed that is not an edit yet. */
  get drafting(): boolean {
    return false;
  }
  /** There is something of the file on the page. */
  abstract readonly shown: boolean;

  /** Joined the room: edits may go out. */
  protected joined = false;
  protected stopped = false;
  /** The room the copy is from; null for no copy. */
  protected roomId: string | null = null;
  private readonly socketOf: (url: string) => SocketLike;
  private socket: SocketLike | null = null;
  private seq = 0;
  private lastRevision: string;
  private cursor: Uint8Array | null = null;
  private attempt = 0;
  private patience = ANSWER_MS;
  private refusals = 0;
  private timers: {
    [name in 'retry' | 'ping' | 'answer' | 'cursor']?: ReturnType<typeof setTimeout>;
  } = {};

  constructor(protected readonly options: LiveOptions) {
    this.socketOf = options.socket ?? ((url) => new WebSocket(url) as unknown as SocketLike);
    this.lastRevision = options.node.current_revision ?? '';
    addEventListener('offline', this.wentOffline);
    addEventListener('online', this.cameOnline);
  }

  /** What the copy has seen of its room, for `Join`; asked for with an empty copy too. */
  protected abstract seen(): Uint8Array | Promise<Uint8Array>;
  /** A room this page has not been in, with the first byte of its content; `State` follows. */
  protected abstract entered(form: number): void;
  /** Sends what is not confirmed, after joining. */
  protected abstract sendAgain(): void;
  /** Something for the copy: `state`, `changed`, `confirmed`, `refused`. */
  protected abstract take(frame: ContentFrame): void;
  /** The file with the edits that did not reach their room before it ended. */
  protected abstract leftover(): Blob | Promise<Blob>;
  /** What was not confirmed is not going to be, and the copy goes. */
  protected abstract takeBack(why: 'TooLarge' | 'ReadOnly'): void;
  /** The copy goes from the page until the room sends its own, so nothing can be typed into one that is over. */
  protected abstract dropCopy(): void;

  /** Makes an edit of what is being typed. */
  settle(): Promise<void> {
    return Promise.resolve();
  }

  save() {
    if (this.joined) this.send(encodeSave());
  }

  /** Where this person's cursor is, for the others. */
  moveCursor(cursor: Uint8Array) {
    this.cursor = cursor;
    this.timers.cursor ??= setTimeout(() => {
      this.timers.cursor = undefined;
      if (this.joined && this.cursor) this.send(encodeCursor(this.cursor));
    }, CURSOR_MS);
  }

  /** Leaves the room. The server saves what it confirmed; what it did not is gone. */
  close() {
    this.stopped = true;
    removeEventListener('offline', this.wentOffline);
    removeEventListener('online', this.cameOnline);
    this.drop();
    this.stopTimer('retry');
  }

  /** For an edit: the server confirms or refuses it by this. */
  protected nextNumber(): number {
    this.seq += 1;
    return this.seq;
  }

  protected sendEdit(seq: number, update: Uint8Array) {
    this.send(encodeEdit(seq, update));
  }

  protected forgetCopy() {
    this.roomId = null;
    this.cursor = null;
    this.dropCopy();
  }

  private readonly wentOffline = () => {
    if (this.socket) this.lost(false);
  };

  private readonly cameOnline = () => {
    if (this.timers.retry === undefined) return;
    this.stopTimer('retry');
    this.attempt = 0;
    this.connect();
  };

  protected connect() {
    const { node, shareId } = this.options;
    const socket = this.socketOf(liveUrl(node.node_id, shareId));
    this.socket = socket;
    socket.binaryType = 'arraybuffer';
    let greeted = false;
    this.patience = ANSWER_MS;
    socket.onopen = () => this.expectAnswer();
    socket.onmessage = ({ data }) => {
      this.stopTimer('answer');
      const frame = data instanceof ArrayBuffer ? decode(data) : null;
      if (frame === null) return this.end('Failed');
      greeted ||= frame.type === 'hello';
      this.receive(frame);
    };
    socket.onclose = ({ code }) => this.closed(code, greeted);
    // A close event always follows and does the work.
    socket.onerror = () => undefined;
  }

  private receive(frame: ServerFrame) {
    switch (frame.type) {
      case 'hello':
        void this.hello(frame);
        break;
      case 'changed':
      case 'confirmed':
        this.unsaved = true;
        this.take(frame);
        break;
      case 'state':
        this.patience = ANSWER_MS;
        this.take(frame);
        break;
      case 'refused':
        this.take(frame);
        break;
      case 'person':
        this.people.set(frame.person, { name: frame.name, cursor: null });
        break;
      case 'personLeft':
        this.people.delete(frame.person);
        break;
      case 'cursorOf': {
        const person = this.people.get(frame.person);
        if (person) this.people.set(frame.person, { ...person, cursor: frame.cursor });
        break;
      }
      case 'saved': {
        const isNew = frame.revisionId !== this.lastRevision;
        this.lastRevision = frame.revisionId;
        this.unsaved = false;
        this.trouble = null;
        this.copied ||= frame.copy;
        // Also said on joining, when there is nothing to save.
        if (isNew) this.options.onsaved?.();
        break;
      }
      case 'saveFailed':
        this.trouble = frame.trouble;
        break;
      case 'rights':
        this.mayEdit = frame.mayEdit;
        // What was on its way is refused, and every later edit would build on it.
        if (!frame.mayEdit && this.waiting > 0) this.takeBack('ReadOnly');
        break;
      case 'pong':
      case 'unknown':
        break;
    }
  }

  private async hello(frame: Extract<ServerFrame, { type: 'hello' }>) {
    this.attempt = 0;
    this.refusals = 0;
    this.unreachable = false;
    if (this.roomId !== null && this.roomId !== frame.roomId && this.waiting > 0) {
      void this.storeLeftover();
      return;
    }
    this.mayEdit = frame.mayEdit;
    // Until the room says that everything is saved.
    this.unsaved = true;
    if (this.roomId !== frame.roomId) {
      this.forgetCopy();
      this.entered(frame.form);
    }
    const { socket } = this;
    const seen = this.seen();
    const known = seen instanceof Uint8Array ? seen : await seen;
    if (this.socket !== socket) return;
    this.patience = STATE_MS;
    this.send(encodeJoin(this.roomId, known));
    this.roomId = frame.roomId;
    this.joined = true;
    this.online = true;
    this.sendAgain();
    if (this.cursor) this.send(encodeCursor(this.cursor));
    this.armPing();
  }

  /**
   * The room these edits belong to has ended. The copy of an old room never goes into a new one, where its edits would
   * count twice: it is stored as a file version of its own, and the server keeps both (ADR-005).
   */
  private async storeLeftover() {
    const { node, shareId, store } = this.options;
    this.drop();
    this.mayEdit = false;
    let content: Blob;
    try {
      content = await this.leftover();
    } catch (cause) {
      console.error('The edits left over could not be written into a file.', cause);
      return this.end('NotStored');
    }
    const stored = await store(content, {
      shareId,
      // A file shared on its own has no folder to name; its revision says where the file goes.
      parentId: node.parent_id ?? node.node_id,
      name: node.name,
      baseRevision: this.lastRevision,
    });
    if (this.stopped) return;
    if (!stored.ok) return this.end('NotStored');
    this.lastRevision = stored.value.revisionId;
    this.copied ||= stored.value.conflictCopy;
    this.forgetCopy();
    this.connect();
  }

  private closed(code: number, greeted: boolean) {
    switch (code) {
      case 4404:
        return this.end('Gone');
      case 4415:
        return this.end('NotText');
      case 4503:
        return this.end('Full');
      case 1002:
        return this.end('Failed');
      case 1009:
      case 4413:
        return this.takeBack('TooLarge');
      case 4401:
        void this.options.checkSession();
        return this.lost(true);
      default:
        return this.lost(greeted);
    }
  }

  protected lost(greeted: boolean) {
    if (this.stopped || this.ended) return;
    this.drop();
    this.stopTimer('retry');
    if (!greeted) {
      this.refusals += 1;
      this.unreachable = !this.shown;
      if (this.refusals === REFUSALS_BEFORE_CHECK) void this.options.checkSession();
    }
    this.timers.retry = setTimeout(
      () => {
        this.timers.retry = undefined;
        this.connect();
      },
      backoffDelay(this.attempt, Math.random),
    );
    this.attempt += 1;
  }

  protected end(why: LiveEnd) {
    this.drop();
    this.ended = why;
    this.mayEdit = false;
  }

  /** Lets go of the socket without waiting for it. */
  private drop() {
    const { socket } = this;
    this.socket = null;
    this.joined = false;
    this.online = false;
    this.people.clear();
    for (const name of ['ping', 'answer', 'cursor'] as const) this.stopTimer(name);
    if (!socket) return;
    socket.onopen = socket.onmessage = socket.onclose = null;
    socket.close(1000);
  }

  private send(frame: Uint8Array) {
    if (this.socket?.readyState === OPEN) this.socket.send(frame);
  }

  private armPing() {
    this.timers.ping = setTimeout(() => {
      this.send(encodePing());
      this.expectAnswer();
      this.armPing();
    }, PING_MS);
  }

  private expectAnswer() {
    this.timers.answer ??= setTimeout(() => this.lost(true), this.patience);
  }

  private stopTimer(name: keyof LiveConnection['timers']) {
    clearTimeout(this.timers[name]);
    this.timers[name] = undefined;
  }
}
