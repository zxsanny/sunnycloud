import { SvelteMap } from 'svelte/reactivity';
import * as Y from 'yjs';
import type { NodeView } from '$lib/api';
import { encodeText } from '$lib/files';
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

/** Edits the server refused. They are gone from the shared text, so the page keeps the text that had them. */
export interface TakenBack {
  why: 'TooLarge' | 'ReadOnly';
  text: string;
}

export interface LivePerson {
  name: string;
  /** Opaque here; the editor reads it. */
  cursor: Uint8Array | null;
}

export interface LiveOptions {
  node: NodeView;
  shareId: string | null;
  /** Stores a text the way an upload does (ADR-005). */
  store: (content: Blob, target: SaveTarget) => Promise<SaveResult>;
  /** One request over REST when the socket is refused again and again: a 401 takes the app to sign-in. */
  checkSession: () => Promise<unknown>;
  onsaved?: () => void;
  socket?: (url: string) => SocketLike;
}

const OPEN = 1;
/** Of one edit. The server closes the socket on a message over 2.5 MiB, and the file ends at 2. */
const MOST_BYTES = 2.4 * 1024 * 1024;
const PING_MS = 30_000;
/** Nothing at all this long after a Ping means a dead socket. */
const ANSWER_MS = 10_000;
/** Cursor moves in this time go out as one. */
const CURSOR_MS = 80;
const REFUSALS_BEFORE_CHECK = 3;
/** The room's changes, so that they are not sent back to it. */
const FROM_ROOM = Symbol('room');

export function liveUrl(nodeId: string, shareId: string | null): string {
  const { protocol, host } = globalThis.location;
  const share = shareId === null ? '' : `received-shares/${encodeURIComponent(shareId)}/`;
  const scheme = protocol === 'https:' ? 'wss' : 'ws';
  return `${scheme}://${host}/api/v1/${share}nodes/${encodeURIComponent(nodeId)}/live`;
}

/**
 * A file that several people edit at once (contract `live_edit.md`, ADR-025). The page holds a copy of the text and
 * edits that; the server merges everyone's edits and saves the file. An edit counts as kept once the server confirmed
 * it: until then it is held here and sent again after a lost connection.
 */
export class LiveFile {
  /** The text on the page; another one when the room is another one. Null until the first answer. */
  text = $state.raw<Y.Text | null>(null);
  online = $state(false);
  /** The first connection failed, so there is nothing to show yet. */
  unreachable = $state(false);
  ended = $state<LiveEnd | null>(null);
  mayEdit = $state(false);
  /** Edits the server has not confirmed. */
  waiting = $state(0);
  /** Something confirmed is not in the file yet; the server saves it by itself. */
  unsaved = $state(false);
  trouble = $state<SaveTrouble | null>(null);
  /** The file had changed outside, so there is a conflict copy now. */
  copied = $state(false);
  takenBack = $state.raw<TakenBack | null>(null);
  readonly people = new SvelteMap<number, LivePerson>();

  private readonly socketOf: (url: string) => SocketLike;
  private socket: SocketLike | null = null;
  private doc = new Y.Doc();
  private roomId: string | null = null;
  private joined = false;
  private form = { bom: false, crlf: false };
  private unconfirmed: { seq: number; update: Uint8Array }[] = [];
  private seq = 0;
  private lastRevision: string;
  private cursor: Uint8Array | null = null;
  private attempt = 0;
  private refusals = 0;
  private stopped = false;
  private timers: {
    [name in 'retry' | 'ping' | 'answer' | 'cursor']?: ReturnType<typeof setTimeout>;
  } = {};

  constructor(private readonly options: LiveOptions) {
    this.socketOf = options.socket ?? ((url) => new WebSocket(url) as unknown as SocketLike);
    this.lastRevision = options.node.current_revision ?? '';
    addEventListener('offline', this.wentOffline);
    addEventListener('online', this.cameOnline);
    this.connect();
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
    this.doc.destroy();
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

  private connect() {
    const { node, shareId } = this.options;
    const socket = this.socketOf(liveUrl(node.node_id, shareId));
    this.socket = socket;
    socket.binaryType = 'arraybuffer';
    let greeted = false;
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
        this.hello(frame);
        break;
      case 'state':
        Y.applyUpdate(this.doc, frame.update, FROM_ROOM);
        this.text = this.doc.getText('text');
        break;
      case 'changed':
        Y.applyUpdate(this.doc, frame.update, FROM_ROOM);
        this.unsaved = true;
        break;
      case 'confirmed':
        this.unconfirmed = this.unconfirmed.filter(({ seq }) => seq > frame.seq);
        this.waiting = this.unconfirmed.length;
        this.unsaved = true;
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
        if (!frame.mayEdit && this.unconfirmed.length > 0) this.takeBack('ReadOnly');
        break;
      case 'pong':
      case 'unknown':
        break;
    }
  }

  private hello(frame: Extract<ServerFrame, { type: 'hello' }>) {
    this.attempt = 0;
    this.refusals = 0;
    this.unreachable = false;
    if (this.roomId !== null && this.roomId !== frame.roomId && this.unconfirmed.length > 0) {
      void this.storeLeftover();
      return;
    }
    this.mayEdit = frame.mayEdit;
    // Until the room says that everything is saved.
    this.unsaved = true;
    this.form = { bom: frame.bom, crlf: frame.crlf };
    if (this.roomId !== frame.roomId) this.startCopy();
    this.send(encodeJoin(this.roomId, Y.encodeStateVector(this.doc)));
    this.roomId = frame.roomId;
    this.joined = true;
    this.online = true;
    this.sendAgain();
    if (this.cursor) this.send(encodeCursor(this.cursor));
    this.armPing();
  }

  /** An empty copy for a room this page has not been in. */
  private startCopy() {
    this.forgetCopy();
    this.doc = new Y.Doc();
    this.cursor = null;
    this.doc.on('update', (update: Uint8Array, origin: unknown) => {
      if (origin !== FROM_ROOM) this.sendEdit(update);
    });
  }

  private sendEdit(update: Uint8Array) {
    this.seq += 1;
    this.unconfirmed.push({ seq: this.seq, update });
    this.waiting = this.unconfirmed.length;
    if (!this.joined) return;
    if (update.length <= MOST_BYTES) return this.send(encodeEdit(this.seq, update));
    // Not in the middle of the edit: the text it is made in goes.
    queueMicrotask(() => {
      if (this.joined && !this.stopped) this.takeBack('TooLarge');
    });
  }

  /** The copy with the refused edits goes, and the room's own text comes back. */
  private takeBack(why: TakenBack['why']) {
    this.takenBack = { why, text: this.doc.getText('text').toString() };
    this.forgetCopy();
    this.lost(true);
  }

  /** What was not confirmed before the connection was lost, as one edit. Merging one twice changes nothing. */
  private sendAgain() {
    if (this.unconfirmed.length === 0) return;
    const update = Y.mergeUpdates(this.unconfirmed.map((edit) => edit.update));
    this.unconfirmed = [];
    this.sendEdit(update);
  }

  /**
   * The room these edits belong to has ended. The copy of an old room never goes into a new one, where all of its text
   * would appear twice: it is stored as a file version of its own, and the server keeps both (ADR-005).
   */
  private async storeLeftover() {
    const { node, shareId, store } = this.options;
    this.drop();
    this.mayEdit = false;
    const text = this.doc.getText('text').toString();
    const stored = await store(encodeText({ ...this.form, text }), {
      shareId,
      // A file shared on its own has no folder to name; its revision says where the text goes.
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

  /** The text goes from the page until the room sends its own, so nothing can be typed into a copy that is over. */
  private forgetCopy() {
    this.doc.destroy();
    this.text = null;
    this.roomId = null;
    this.unconfirmed = [];
    this.waiting = 0;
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

  private lost(greeted: boolean) {
    this.drop();
    if (!greeted) {
      this.refusals += 1;
      this.unreachable = this.text === null;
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

  private end(why: LiveEnd) {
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
    this.timers.answer ??= setTimeout(() => this.lost(true), ANSWER_MS);
  }

  private stopTimer(name: keyof LiveFile['timers']) {
    clearTimeout(this.timers[name]);
    this.timers[name] = undefined;
  }
}
