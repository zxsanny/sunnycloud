import * as Y from 'yjs';
import { encodeText } from '$lib/files';
import {
  LiveConnection,
  MOST_BYTES,
  type ContentFrame,
  type LiveOptions,
} from './connection.svelte';

/** Edits the server refused. They are gone from the shared text, so the page keeps the text that had them. */
export interface TakenBack {
  why: 'TooLarge' | 'ReadOnly';
  text: string;
}

/** The room's changes, so that they are not sent back to it. */
const FROM_ROOM = Symbol('room');

/** A text that several people edit at once: its copy is a Yjs document, and merging an edit twice changes nothing. */
export class LiveFile extends LiveConnection {
  /** The text on the page; another one when the room is another one. Null until the first answer. */
  text = $state.raw<Y.Text | null>(null);
  waiting = $state(0);
  takenBack = $state.raw<TakenBack | null>(null);

  private doc = new Y.Doc();
  private form = { bom: false, crlf: false };
  private unconfirmed: { seq: number; update: Uint8Array }[] = [];

  constructor(options: LiveOptions) {
    super(options);
    this.connect();
  }

  get shown() {
    return this.text !== null;
  }

  override close() {
    super.close();
    this.doc.destroy();
  }

  protected seen() {
    return Y.encodeStateVector(this.doc);
  }

  protected entered(form: number) {
    this.form = { bom: (form & 1) !== 0, crlf: (form & 2) !== 0 };
    this.doc = new Y.Doc();
    this.doc.on('update', (update: Uint8Array, origin: unknown) => {
      if (origin !== FROM_ROOM) this.edited(update);
    });
  }

  protected take(frame: ContentFrame) {
    switch (frame.type) {
      case 'state':
        Y.applyUpdate(this.doc, frame.update, FROM_ROOM);
        this.text = this.doc.getText('text');
        break;
      case 'changed':
        Y.applyUpdate(this.doc, frame.update, FROM_ROOM);
        break;
      case 'confirmed':
        this.unconfirmed = this.unconfirmed.filter(({ seq }) => seq > frame.seq);
        this.waiting = this.unconfirmed.length;
        break;
      case 'refused':
        // Never said of a text.
        break;
    }
  }

  private edited(update: Uint8Array) {
    const seq = this.nextNumber();
    this.unconfirmed.push({ seq, update });
    this.waiting = this.unconfirmed.length;
    if (!this.joined) return;
    if (update.length <= MOST_BYTES) return this.sendEdit(seq, update);
    // Not in the middle of the edit: the text it is made in goes.
    queueMicrotask(() => {
      if (this.joined && !this.stopped) this.takeBack('TooLarge');
    });
  }

  /** The copy with the refused edits goes, and the room's own text comes back. */
  protected takeBack(why: TakenBack['why']) {
    this.takenBack = { why, text: this.doc.getText('text').toString() };
    this.forgetCopy();
    this.lost(true);
  }

  protected sendAgain() {
    if (this.unconfirmed.length === 0) return;
    const update = Y.mergeUpdates(this.unconfirmed.map((edit) => edit.update));
    this.unconfirmed = [];
    this.edited(update);
  }

  protected leftover() {
    return encodeText({ ...this.form, text: this.doc.getText('text').toString() });
  }

  protected dropCopy() {
    this.doc.destroy();
    this.text = null;
    this.unconfirmed = [];
    this.waiting = 0;
  }
}
