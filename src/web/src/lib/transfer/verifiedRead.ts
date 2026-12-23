import type { Api, ApiError } from '$lib/api';
import { hex } from './blocks';
import type { ContentSource, DownloadFailure } from './protocol';
import type { WasmApi } from './wasm';

/** One ranged request reads four blocks: big enough to keep the link busy, small enough to bound the heap. */
const BLOCKS_PER_RANGE = 4;

/** Why a download, or one file of it, came to its end. */
export class Ended extends Error {
  constructor(readonly reason: DownloadFailure) {
    super(reason);
  }
}

export function downloadFailureOf(error: ApiError): DownloadFailure {
  if (error.kind === 'http') {
    if (error.reason === 'holders_offline') return 'HoldersOffline';
    if (error.status === 403 || error.status === 401) return 'Forbidden';
    if (error.status === 404) return 'NotFound';
  }
  return 'Network';
}

/** Whatever goes wrong with the place where the bytes go is one failure for the page. */
export async function saving<T>(work: () => Promise<T>): Promise<T> {
  try {
    return await work();
  } catch (cause) {
    if (cause instanceof Ended) throw cause;
    console.error('The download could not be written.', cause);
    throw new Ended('SaveFailed');
  }
}

export interface RemoteFile {
  source: ContentSource;
  size: number;
  hash: string;
}

/** What the reader does with the bytes it brings, and how it learns that nobody wants them any more. */
export interface ReadTarget {
  write: (block: Uint8Array) => Promise<void>;
  progress: (bytesDone: number) => void;
  cancelled: () => boolean;
}

/**
 * Reads a file in ranged pulls of four 2 MiB blocks. Each block is hashed with sync-core-wasm and written as it
 * arrives, and the roll-up of the block hashes must equal the server's file hash. Throws `Ended`.
 */
export class VerifiedReader {
  constructor(
    private readonly wasm: WasmApi,
    private readonly api: Api,
  ) {}

  async read({ source, size, hash }: RemoteFile, target: ReadTarget): Promise<void> {
    const { wasm } = this;
    const block = wasm.block_size();
    const count = Math.ceil(size / block);
    const hashes = new Uint8Array(count * 32);
    const buffer = new Uint8Array(Math.min(block, size));
    let index = 0;
    let done = 0;

    const finishBlock = async (length: number) => {
      if (target.cancelled()) throw new Ended('Cancelled');
      const bytes = buffer.subarray(0, length);
      hashes.set(wasm.hash_block(bytes), index * 32);
      index += 1;
      await saving(() => target.write(bytes));
      done += length;
      target.progress(done);
    };

    for (let start = 0; start < size; start += block * BLOCKS_PER_RANGE) {
      const end = Math.min(size, start + block * BLOCKS_PER_RANGE) - 1;
      const answer = await this.api.getContentRange(source, start, end);
      if (!answer.ok) throw new Ended(downloadFailureOf(answer.error));
      // 200 is the whole file, which only a request for all of it may get; anything else is not the bytes asked for.
      const { status, body } = answer.value;
      const whole = start === 0 && end + 1 === size;
      if (body === null || !(status === 206 || (status === 200 && whole)))
        throw new Ended('Network');
      await this.readRange(body, end - start + 1, buffer, finishBlock);
    }
    if (index !== count) throw new Ended('Network');
    if (hex(wasm.rollup(hashes)) !== hash.toLowerCase()) throw new Ended('HashMismatch');
  }

  /** Fills `buffer` from the stream; every full buffer (and the last, shorter one) goes to `finishBlock`. */
  private async readRange(
    body: ReadableStream<Uint8Array>,
    expected: number,
    buffer: Uint8Array,
    finishBlock: (length: number) => Promise<void>,
  ) {
    const reader = body.getReader();
    let filled = 0;
    let total = 0;
    try {
      for (;;) {
        let chunk: ReadableStreamReadResult<Uint8Array>;
        try {
          chunk = await reader.read();
        } catch (cause) {
          console.warn('The download stream ended with an error.', cause);
          throw new Ended('Network');
        }
        if (chunk.done) break;
        let from = 0;
        while (from < chunk.value.length) {
          const take = Math.min(chunk.value.length - from, buffer.length - filled);
          buffer.set(chunk.value.subarray(from, from + take), filled);
          filled += take;
          from += take;
          total += take;
          if (total > expected) throw new Ended('Network');
          if (filled === buffer.length) {
            await finishBlock(filled);
            filled = 0;
          }
        }
      }
    } finally {
      reader.releaseLock();
    }
    if (total !== expected) throw new Ended('Network');
    if (filled > 0) await finishBlock(filled);
  }
}
