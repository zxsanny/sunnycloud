// The messages of the Office process (contract `office_process.md`): length as a little-endian u32, counted from the
// kind on, the kind as one byte, the bytes.

/** Bytes of the largest message either side takes. */
export const MOST_BYTES = 64 << 20;

const HEAD = 5;

export interface Message {
  kind: number;
  bytes: Uint8Array;
}

/** The messages in a stream of bytes, however it is cut. Throws at one no server sends. */
export async function* messages(stream: AsyncIterable<Uint8Array>): AsyncGenerator<Message> {
  let chunks: Uint8Array[] = [];
  let have = 0;
  for await (const chunk of stream) {
    chunks.push(chunk);
    have += chunk.length;
    while (have >= HEAD) {
      if (chunks[0]!.length < HEAD) chunks = [Buffer.concat(chunks)];
      const length = Buffer.from(chunks[0]!).readUInt32LE(0) - 1;
      if (length < 0 || length > MOST_BYTES) throw new Error('a message of an impossible length');
      if (have < HEAD + length) break;
      const all = Buffer.concat(chunks);
      const rest = all.subarray(HEAD + length);
      yield { kind: all[HEAD - 1]!, bytes: new Uint8Array(all.subarray(HEAD, HEAD + length)) };
      chunks = [rest];
      have = rest.length;
    }
  }
}

export function frame({ kind, bytes }: Message): Uint8Array {
  if (bytes.length > MOST_BYTES) throw new Error('an answer above the limit');
  const head = Buffer.alloc(HEAD);
  head.writeUInt32LE(bytes.length + 1, 0);
  head[HEAD - 1] = kind;
  return Buffer.concat([head, bytes]);
}

/** Several texts in one message, each behind its length. */
export function split(bytes: Uint8Array): Uint8Array[] {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
  const found: Uint8Array[] = [];
  for (let at = 0; at < bytes.length;) {
    const end = at + 4 + view.getUint32(at, true);
    if (end > bytes.length) throw new Error('a list that is cut off');
    found.push(bytes.subarray(at + 4, end));
    at = end;
  }
  return found;
}
