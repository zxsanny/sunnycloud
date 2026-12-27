import { Reader } from '@zip.js/zip.js/lib/zip-core-native.js';
import type { Api } from '$lib/api';
import type { ContentSource } from '../protocol';
import { downloadFailureOf } from '../verifiedRead';
import { ArchiveEnded } from './ended';

/** Read in one request, and all that is kept of the zip in memory. */
const WINDOW = 4 * 1024 * 1024;
/** The list of contents is read in one piece; one that is longer is no list a person made. */
const MAX_READ = 64 * 1024 * 1024;

/**
 * A zip on the server, read in the pieces that are needed: one file is taken out of a large zip without downloading the
 * rest. `source` is a revision, so all pieces are of the same zip.
 */
export class RemoteReader extends Reader<ContentSource> {
  private start = 0;
  private window: Uint8Array = new Uint8Array();

  constructor(
    private readonly api: Pick<Api, 'getContentRange'>,
    private readonly source: ContentSource,
    size: number,
    private readonly cancelled: () => boolean,
  ) {
    super(source);
    this.size = size;
  }

  override async readUint8Array(index: number, length: number): Promise<Uint8Array> {
    const end = Math.min(this.size, index + length);
    if (index < 0 || end <= index) return new Uint8Array();
    if (end - index > MAX_READ) throw new ArchiveEnded('Unsupported');
    if (index < this.start || end > this.start + this.window.length) {
      this.window = await this.fetch(index, Math.min(this.size, Math.max(end, index + WINDOW)));
      this.start = index;
    }
    return this.window.slice(index - this.start, end - this.start);
  }

  private async fetch(start: number, end: number): Promise<Uint8Array> {
    if (this.cancelled()) throw new ArchiveEnded('Cancelled');
    const answer = await this.api.getContentRange(this.source, start, end - 1);
    if (!answer.ok) throw new ArchiveEnded(downloadFailureOf(answer.error));
    const { status, body } = answer.value;
    const whole = start === 0 && end === this.size;
    if (body === null || !(status === 206 || (status === 200 && whole)))
      throw new ArchiveEnded('Network');
    let bytes: Uint8Array;
    try {
      bytes = new Uint8Array(await new Response(body as BodyInit).arrayBuffer());
    } catch (cause) {
      console.warn('A part of the zip could not be read.', cause);
      throw new ArchiveEnded('Network');
    }
    if (bytes.length !== end - start) throw new ArchiveEnded('Network');
    return bytes;
  }
}
