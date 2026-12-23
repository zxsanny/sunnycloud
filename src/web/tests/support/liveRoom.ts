import * as Y from 'yjs';

export const ROOM = '0190aaaa-0000-7000-8000-0000000000a1';
export const NEXT_ROOM = '0190aaaa-0000-7000-8000-0000000000a2';

const idBytes = (id: string) =>
  Uint8Array.from(id.replaceAll('-', '').match(/../g) ?? [], (h) => parseInt(h, 16));
const u32 = (value: number) => {
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setUint32(0, value, true);
  return bytes;
};
const join = (...parts: (Uint8Array | number[])[]) =>
  Uint8Array.from(parts.flatMap((part) => [...part]));

export const told = {
  person: (person: number, name: string) =>
    join([0x24], u32(person), [1], new TextEncoder().encode(name)),
  cursorOf: (person: number, cursor: Uint8Array) => join([0x26], u32(person), cursor),
  confirmed: (seq: number) => join([0x23], u32(seq)),
  saved: (revisionId: string, copy = false) => join([0x27], idBytes(revisionId), [copy ? 1 : 0]),
  saveFailed: (why: number) => Uint8Array.from([0x28, why]),
  rights: (mayEdit: boolean) => Uint8Array.from([0x29, mayEdit ? 1 : 0]),
};

/** The server's side of `live_edit.md` for one person, with the text merged by the same library family. */
export class LiveRoom {
  doc = new Y.Doc();
  id = ROOM;
  mayEdit = true;
  form = 0;
  /** Off: edits stay unconfirmed, as when the answer is lost. */
  confirms = true;
  /** The revision that has everything; empty while something is not saved. */
  saved = '0190aaaa-0000-7000-8000-00000000f002';
  saves = 0;
  cursors: Uint8Array[] = [];
  edits: { seq: number; update: Uint8Array }[] = [];

  constructor(
    text: string,
    readonly tell: (frame: Uint8Array) => void,
  ) {
    this.doc.getText('text').insert(0, text);
  }

  get text() {
    return this.doc.getText('text').toString();
  }

  /** A room that began after the one before had ended. */
  replace(text: string) {
    this.doc = new Y.Doc();
    this.doc.getText('text').insert(0, text);
    this.id = NEXT_ROOM;
  }

  greet() {
    this.tell(join([0x20, 1], u32(1), [this.mayEdit ? 1 : 0], idBytes(this.id), [this.form]));
  }

  /** An edit of somebody else. */
  edit(change: (text: Y.Text) => void) {
    const before = Y.encodeStateVector(this.doc);
    change(this.doc.getText('text'));
    this.tell(join([0x22], Y.encodeStateAsUpdate(this.doc, before)));
  }

  receive(frame: Uint8Array) {
    const view = new DataView(frame.buffer, frame.byteOffset, frame.byteLength);
    switch (frame[0]) {
      case 0x01:
        this.tell(join([0x21], Y.encodeStateAsUpdate(this.doc, frame.slice(17))));
        if (this.saved) this.tell(told.saved(this.saved));
        break;
      case 0x02: {
        const seq = view.getUint32(1, true);
        this.edits.push({ seq, update: frame.slice(5) });
        Y.applyUpdate(this.doc, frame.slice(5));
        if (this.confirms) this.tell(told.confirmed(seq));
        break;
      }
      case 0x03:
        this.cursors.push(frame.slice(1));
        break;
      case 0x04:
        this.saves += 1;
        break;
      case 0x05:
        this.tell(Uint8Array.from([0x2a]));
        break;
    }
  }
}
