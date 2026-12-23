import { readFileSync } from 'node:fs';
import * as excel from '$excel-wasm/sunnycloud_excel';
import type { WorkerLike } from '../../src/lib/live/sheet/engine';
import type { FromWorker, ToWorker } from '../../src/lib/live/sheet/protocol';
import { serve } from '../../src/lib/live/sheet/serve';
import { NEXT_ROOM, ROOM, told } from './liveRoom';

/** The Excel engine of the page, in the process of the test; answers come a moment later, as from a Worker. */
export function engineHere(): WorkerLike {
  excel.initSync({ module: readFileSync('wasm/excel/sunnycloud_excel_bg.wasm') });
  const answer = serve(excel);
  let ended = false;
  const worker: WorkerLike = {
    onmessage: null,
    onerror: null,
    postMessage(message: ToWorker) {
      const copy = structuredClone(message);
      queueMicrotask(() => {
        if (ended) return;
        const data: FromWorker = answer(copy);
        worker.onmessage?.({ data });
      });
    },
    terminate: () => (ended = true),
  };
  return worker;
}

const bytes = (id: string) =>
  Uint8Array.from(id.replaceAll('-', '').match(/../g) ?? [], (h) => parseInt(h, 16));
const join = (...parts: (Uint8Array | number[])[]) =>
  Uint8Array.from(parts.flatMap((part) => [...part]));
function number(size: 4 | 8, value: number, kind: 'whole' | 'float' = 'whole') {
  const made = new Uint8Array(size);
  const view = new DataView(made.buffer);
  if (kind === 'float') view.setFloat64(0, value, true);
  else if (size === 4) view.setUint32(0, value, true);
  else view.setBigUint64(0, BigInt(value), true);
  return made;
}
const behindLength = (part: Uint8Array) => join(number(4, part.length), part);

/**
 * The server's side of `live_edit.md` for one person's workbook. It takes edits as they are, so somebody else's may
 * only come while nothing is on its way.
 */
export class SheetRoom {
  id = ROOM;
  mayEdit = true;
  /** Off: edits stay unconfirmed, as when the answer is lost. */
  confirms = true;
  log: Uint8Array[] = [];
  /** What has come and was not confirmed, by its number. */
  held: { seq: number; entry: Uint8Array }[] = [];
  cursors: Uint8Array[] = [];
  private others = 0;

  constructor(
    private file: Uint8Array,
    private readonly tell: (frame: Uint8Array) => void,
  ) {}

  greet() {
    this.tell(join([0x20, 1], number(4, 1), [this.mayEdit ? 1 : 0], bytes(this.id), [4]));
  }

  /** A room that began after the one before had ended. */
  replace(file: Uint8Array) {
    Object.assign(this, { id: NEXT_ROOM, file, log: [], held: [] });
  }

  /** An edit of somebody else. */
  edit(edit: object) {
    this.others += 1;
    const entry = new TextEncoder().encode(JSON.stringify({ id: this.others, act: { edit } }));
    this.log.push(entry);
    this.tell(join([0x22], entry));
  }

  /** What was sent last had come over an older connection too. */
  arrived() {
    const entry = this.held.at(-1)?.entry ?? new Uint8Array();
    this.log.push(entry);
    this.tell(join([0x22], entry));
  }

  refuse(why: string) {
    const { seq = 0 } = this.held.shift() ?? {};
    this.tell(join([0x2b], number(4, seq), new TextEncoder().encode(why)));
  }

  confirm() {
    for (const { seq, entry } of this.held.splice(0)) {
      this.log.push(entry);
      this.tell(told.confirmed(seq));
    }
  }

  receive(frame: Uint8Array) {
    const view = new DataView(frame.buffer, frame.byteOffset, frame.byteLength);
    if (frame[0] === 0x01) {
      const known = frame.length === 25 ? Number(view.getBigUint64(17, true)) : null;
      const file = known === null ? this.file : new Uint8Array();
      const entries = this.log.slice(known ?? 0).map(behindLength);
      const start = [number(8, known ?? 0), number(8, 46_379.5, 'float'), behindLength(file)];
      this.tell(join([0x21], ...start, ...entries));
    } else if (frame[0] === 0x02) {
      this.held.push({ seq: view.getUint32(1, true), entry: frame.slice(13) });
      if (this.confirms) this.confirm();
    } else if (frame[0] === 0x03) this.cursors.push(frame.slice(1));
    else if (frame[0] === 0x05) this.tell(Uint8Array.from([0x2a]));
  }
}
