import * as Y from 'yjs';
import {
  LiveConnection,
  MOST_BYTES,
  type ContentFrame,
  type LiveOptions,
} from '../connection.svelte';
import type { TakenBack } from '../liveFile.svelte';
import { WordDocument } from './document';

const NOTHING = new Uint8Array();
/** The room only asks whether the page has the file. */
const HAS_FILE = Uint8Array.of(1);

/** A Word document that several people edit at once. Merging an edit twice changes nothing. */
export class LiveWord extends LiveConnection {
  /** The document on the page; another one when the room is another one. Null until it is open. */
  word = $state.raw<WordDocument | null>(null);
  waiting = $state(0);
  takenBack = $state.raw<TakenBack | null>(null);

  /** Goes on when the document that is being opened is there, or is not wanted any more. */
  private opening: Promise<void> | null = null;
  /** What came while it was being opened. */
  private late: Uint8Array[] = [];
  private unconfirmed: { seq: number; update: Uint8Array }[] = [];

  constructor(options: LiveOptions) {
    super(options);
    this.connect();
  }

  get shown() {
    return this.word !== null;
  }

  override close() {
    super.close();
    this.dropCopy();
  }

  protected async seen() {
    await this.opening;
    return this.word ? HAS_FILE : NOTHING;
  }

  protected entered() {
    // The file comes with the state.
  }

  protected take(frame: ContentFrame) {
    switch (frame.type) {
      case 'state':
        this.takeState(frame.update);
        break;
      case 'changed':
        if (this.opening) this.late.push(frame.update);
        else this.word?.take(frame.update);
        break;
      case 'confirmed':
        this.unconfirmed = this.unconfirmed.filter(({ seq }) => seq > frame.seq);
        this.waiting = this.unconfirmed.length;
        break;
      case 'refused':
        // Never said of a Word document.
        break;
    }
  }

  private takeState(bytes: Uint8Array) {
    const [file, ...states] = parts(bytes);
    if (this.word) {
      for (const state of states) this.word.take(state);
      return;
    }
    if (!file?.length) return this.end('Failed');
    const opening = this.open(file, states, () => this.opening === opening);
    this.opening = opening;
  }

  private async open(file: Uint8Array, states: Uint8Array[], isWanted: () => boolean) {
    // Then `opening` is set, whatever happens.
    await Promise.resolve();
    try {
      const word = await WordDocument.open(file, states, (update) => this.edited(update));
      if (!isWanted()) return word.destroy();
      for (const update of this.late) word.take(update);
      this.word = word;
    } catch (cause) {
      if (!isWanted()) return;
      console.error('The document was not opened.', cause);
      this.end('Failed');
    }
    this.late = [];
    this.opening = null;
  }

  private edited(update: Uint8Array) {
    const seq = this.nextNumber();
    this.unconfirmed.push({ seq, update });
    this.waiting = this.unconfirmed.length;
    if (!this.joined) return;
    if (update.length <= MOST_BYTES) return this.sendEdit(seq, update);
    // Not in the middle of the edit: the document it is made in goes.
    queueMicrotask(() => {
      if (this.joined && !this.stopped) this.takeBack('TooLarge');
    });
  }

  protected takeBack(why: TakenBack['why']) {
    this.takenBack = { why, text: this.word?.text() ?? '' };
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
    if (!this.word) throw new Error('there is no document');
    return this.word.toFile();
  }

  protected dropCopy() {
    this.word?.destroy();
    this.word = null;
    this.opening = null;
    this.late = [];
    this.unconfirmed = [];
    this.waiting = 0;
  }
}

/** Parts behind their lengths. */
function parts(bytes: Uint8Array): Uint8Array[] {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const all: Uint8Array[] = [];
  for (let at = 0; at + 4 <= bytes.length;) {
    const end = at + 4 + view.getUint32(at, true);
    all.push(bytes.slice(at + 4, end));
    at = end;
  }
  return all;
}
