/** The frames of `live_edit.md`: one byte for the type, little-endian numbers, the rest as bytes. */

const PROTOCOL = 1;

export type SaveTrouble = 'NoSpace' | 'Gone' | 'Loss' | 'Other';

/** By the byte in `SaveFailed`; 3 and anything a newer server says is `Other`. */
const TROUBLES: Record<number, SaveTrouble> = { 1: 'NoSpace', 2: 'Gone', 4: 'Loss' };

export type ServerFrame =
  | {
      type: 'hello';
      person: number;
      mayEdit: boolean;
      roomId: string;
      /** What the content is and how its file is written; a subclass of the connection reads it. */
      form: number;
    }
  | { type: 'state' | 'changed'; update: Uint8Array }
  | { type: 'confirmed'; seq: number }
  | { type: 'refused'; seq: number; why: string }
  | { type: 'person'; person: number; mayEdit: boolean; name: string }
  | { type: 'personLeft'; person: number }
  | { type: 'cursorOf'; person: number; cursor: Uint8Array }
  | { type: 'saved'; revisionId: string; copy: boolean }
  | { type: 'saveFailed'; trouble: SaveTrouble }
  | { type: 'rights'; mayEdit: boolean }
  | { type: 'pong' }
  /** A newer server may send frames this build does not know. */
  | { type: 'unknown' };

const uuidOf = (bytes: Uint8Array) =>
  Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0'))
    .join('')
    .replace(/^(.{8})(.{4})(.{4})(.{4})(.{12})$/, '$1-$2-$3-$4-$5');

const bytesOfUuid = (id: string) =>
  Uint8Array.from(id.replaceAll('-', '').match(/../g) ?? [], (hex) => parseInt(hex, 16));

/** Null for a frame that breaks the contract, or for a protocol version this build does not speak. */
export function decode(data: ArrayBuffer): ServerFrame | null {
  const bytes = new Uint8Array(data);
  const view = new DataView(data);
  const fixed = (length: number) => bytes.length === length;
  switch (bytes[0]) {
    case 0x20:
      if (!fixed(24) || bytes[1] !== PROTOCOL) return null;
      return {
        type: 'hello',
        person: view.getUint32(2, true),
        mayEdit: bytes[6] === 1,
        roomId: uuidOf(bytes.subarray(7, 23)),
        form: view.getUint8(23),
      };
    case 0x21:
      return { type: 'state', update: bytes.subarray(1) };
    case 0x22:
      return { type: 'changed', update: bytes.subarray(1) };
    case 0x23:
      return fixed(5) ? { type: 'confirmed', seq: view.getUint32(1, true) } : null;
    case 0x24:
      if (bytes.length < 6) return null;
      return {
        type: 'person',
        person: view.getUint32(1, true),
        mayEdit: bytes[5] === 1,
        name: new TextDecoder().decode(bytes.subarray(6)),
      };
    case 0x25:
      return fixed(5) ? { type: 'personLeft', person: view.getUint32(1, true) } : null;
    case 0x26:
      if (bytes.length < 5) return null;
      return { type: 'cursorOf', person: view.getUint32(1, true), cursor: bytes.subarray(5) };
    case 0x27:
      if (!fixed(18)) return null;
      return { type: 'saved', revisionId: uuidOf(bytes.subarray(1, 17)), copy: bytes[17] === 1 };
    case 0x28:
      if (!fixed(2)) return null;
      return {
        type: 'saveFailed',
        trouble: TROUBLES[view.getUint8(1)] ?? 'Other',
      };
    case 0x29:
      return fixed(2) ? { type: 'rights', mayEdit: bytes[1] === 1 } : null;
    case 0x2b:
      if (bytes.length < 5) return null;
      return {
        type: 'refused',
        seq: view.getUint32(1, true),
        why: new TextDecoder().decode(bytes.subarray(5)),
      };
    case 0x2a:
      return { type: 'pong' };
    default:
      return bytes.length === 0 ? null : { type: 'unknown' };
  }
}

function frame(type: number, ...parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(1 + parts.reduce((sum, part) => sum + part.length, 0));
  out[0] = type;
  let at = 1;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

/** `roomId`: the room this copy of the text is from, or null for none. */
export const encodeJoin = (roomId: string | null, stateVector: Uint8Array) =>
  frame(0x01, roomId === null ? new Uint8Array(16) : bytesOfUuid(roomId), stateVector);

function number32(value: number): Uint8Array {
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setUint32(0, value, true);
  return bytes;
}

export const encodeEdit = (seq: number, update: Uint8Array) => frame(0x02, number32(seq), update);

/** What a room says; the server's own are in `src/components/22_live_edit/src/wire.rs`. */
export function encodeHello(roomId: string, mayEdit: boolean, form: number): Uint8Array {
  const person = Uint8Array.of(1, 0, 0, 0);
  return frame(
    0x20,
    Uint8Array.of(PROTOCOL),
    person,
    Uint8Array.of(mayEdit ? 1 : 0),
    bytesOfUuid(roomId),
    Uint8Array.of(form),
  );
}
export const encodeState = (update: Uint8Array) => frame(0x21, update);
export const encodeConfirmed = (seq: number) => frame(0x23, number32(seq));
export const encodeRefused = (seq: number, why: string) =>
  frame(0x2b, number32(seq), new TextEncoder().encode(why));
export const encodeSaved = (revisionId: string, copy: boolean) =>
  frame(0x27, bytesOfUuid(revisionId), Uint8Array.of(copy ? 1 : 0));
export const encodeSaveFailed = (trouble: SaveTrouble) =>
  frame(0x28, Uint8Array.of({ NoSpace: 1, Gone: 2, Other: 3, Loss: 4 }[trouble]));
export const encodePong = () => frame(0x2a);

export const encodeCursor = (cursor: Uint8Array) => frame(0x03, cursor);
export const encodeSave = () => frame(0x04);
export const encodePing = () => frame(0x05);
