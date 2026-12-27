import {
  BlobReader,
  configure,
  ERR_ENCRYPTED,
  ERR_ENCRYPTED_CENTRAL_DIRECTORY,
  ERR_INVALID_AUTHENTICATION_CODE,
  ERR_INVALID_COMPRESSED_DATA,
  ERR_INVALID_CRC32,
  ERR_INVALID_PASSWORD,
  ERR_INVALID_UNCOMPRESSED_SIZE,
  ERR_SPLIT_ZIP_FILE,
  ERR_UNSUPPORTED_COMPRESSION,
  ERR_UNSUPPORTED_ENCRYPTION,
  ZipReader,
  ZipWriter,
  type Entry,
  type FileEntry,
} from '@zip.js/zip.js/lib/zip-core-native.js';
import { discard, throttled, type RewritableSink } from '../download';
import type {
  ArchiveFailure,
  ArchiveMessage,
  Extracted,
  LeftOut,
  RemoteZip,
  ZipEntry,
  ZipItem,
} from '../protocol';
import { Ended, saving, VerifiedReader } from '../verifiedRead';
import type { ZipDeps } from '../zipEngine';
import { FolderNames } from '../zipNames';
import { ZipSource } from '../zipSource';
import { ArchiveEnded } from './ended';
import { EntryPaths } from './paths';
import { RemoteReader } from './remoteReader';

// The library's own workers start from a blob: URL, which the CSP does not allow; this code is in a Worker already.
configure({ useWebWorkers: false });

/** As many as one upload takes. */
const MAX_ENTRIES = 100_000;
/** Packed already: packing them again costs time and saves nothing. */
const STORED =
  /\.(jpe?g|png|gif|webp|heic|avif|mp4|mov|m4v|mkv|webm|mts|m2ts|mp3|m4a|aac|ogg|opus|flac|zip|7z|rar|gz|xz|bz2|zst|docx|xlsx|pptx|pdf)$/i;

const UNSUPPORTED: readonly string[] = [
  ERR_ENCRYPTED_CENTRAL_DIRECTORY,
  ERR_SPLIT_ZIP_FILE,
  ERR_UNSUPPORTED_COMPRESSION,
  ERR_UNSUPPORTED_ENCRYPTION,
];
const DAMAGED: readonly string[] = [
  ERR_INVALID_AUTHENTICATION_CODE,
  ERR_INVALID_COMPRESSED_DATA,
  ERR_INVALID_CRC32,
  ERR_INVALID_UNCOMPRESSED_SIZE,
];

type Message<T extends ArchiveMessage['type']> = Extract<ArchiveMessage, { type: T }>;
/** An entry as the library read it, with the path it is made at. */
interface Listed {
  entry: Entry;
  path: string;
}

/** The last moment that a date with four digits for its year can say. */
const LAST_DATE = Date.UTC(9999, 11, 31);
/** A zip can hold any number as a date; the server refuses what is no date. */
function modifiedOf({ lastModDate }: Entry): number {
  const time = lastModDate.getTime();
  return time >= 0 && time <= LAST_DATE ? time : Date.now();
}

const isFile = (entry: Entry): entry is FileEntry => !entry.directory;

/** Names without a known encoding are of old Windows programs, which wrote in the code page of the country. */
function decodeText(value: Uint8Array, encoding: string): string | undefined {
  const cyrillic = /^(uk|ru|be|bg)\b/.test(globalThis.navigator?.language ?? '');
  return cyrillic && encoding !== 'utf-8' ? new TextDecoder('ibm866').decode(value) : undefined;
}

/**
 * Reads the zips of the person and makes new ones. Nothing in a zip is trusted: its names are made safe, its sizes are
 * counted while they are unpacked, and a file is only good when its checksum is.
 */
export class ArchiveEngine extends ZipSource {
  private readonly reader: VerifiedReader;

  constructor(private readonly deps: ZipDeps) {
    super(deps);
    this.reader = new VerifiedReader(deps.wasm, deps.api);
  }

  /** Never rejects: every end is reported to the page. */
  async handle(m: ArchiveMessage): Promise<void> {
    this.running.add(m.job);
    const sinks: RewritableSink[] = [];
    try {
      if (m.type === 'zipList') await this.list(m);
      else if (m.type === 'unzip') await this.unzip(m, sinks);
      else await this.pack(m, sinks);
    } catch (cause) {
      for (const sink of sinks) await discard(sink);
      const ended = cause instanceof ArchiveEnded || cause instanceof Ended;
      if (!ended) console.error('The zip hit an unexpected error.', cause);
      this.deps.post({
        type: 'archiveFailed',
        job: m.job,
        reason: ended ? cause.reason : 'NotAZip',
        path: cause instanceof ArchiveEnded ? cause.path : undefined,
      });
    } finally {
      this.running.delete(m.job);
    }
  }

  private async list(m: Message<'zipList'>) {
    const listed = await this.entriesOf(this.open(m.job, m.zip));
    const entries = listed.map(({ entry, path }, at): ZipEntry => ({
      at,
      path,
      folder: entry.directory,
      size: entry.uncompressedSize,
      modified: modifiedOf(entry),
      encrypted: entry.encrypted,
    }));
    this.deps.post({ type: 'zipListed', job: m.job, entries });
  }

  private async unzip(m: Message<'unzip'>, sinks: RewritableSink[]) {
    const listed = await this.entriesOf(this.open(m.job, m.zip));
    const chosen = m.entries.flatMap((at) => listed[at] ?? []);
    const folders = chosen.filter(({ entry }) => entry.directory).map(({ path }) => path);
    const packed = chosen
      .flatMap(({ entry, path }) => (isFile(entry) ? { entry, path } : []))
      .sort((a, b) => a.entry.offset - b.entry.offset);
    const size = packed.reduce((sum, { entry }) => sum + entry.uncompressedSize, 0);
    if (m.maxBytes !== null && size > m.maxBytes) throw new ArchiveEnded('TooLarge');
    if (!m.password && packed.some(({ entry }) => entry.encrypted))
      throw new ArchiveEnded('NeedsPassword');
    const sink = await this.openSink(m.sink, sinks);
    const files: Extracted[] = [];
    let done = 0;
    const progress = this.progress(m.job, size);
    for (const { entry, path } of packed) {
      const start = done;
      await this.extract(m.job, entry, path, m.password, async (chunk) => {
        await saving(() => sink.write(chunk));
        done += chunk.length;
        progress(done);
      });
      files.push({ path, start, size: done - start, modified: modifiedOf(entry) });
    }
    const file = await this.commit(m.job, sink, sinks);
    this.deps.post({ type: 'unzipped', job: m.job, file, files, folders });
  }

  /** Unpacks one file and checks it. What was written of a file that turns out bad is dropped with the whole job. */
  private async extract(
    job: string,
    entry: FileEntry,
    path: string,
    password: string | null,
    write: (chunk: Uint8Array) => Promise<void>,
  ) {
    let left = entry.uncompressedSize;
    const target = new WritableStream<Uint8Array>({
      write: async (chunk) => {
        this.assertRunning(job);
        left -= chunk.length;
        // It says it is smaller than it is: a zip made to fill the disk.
        if (left < 0) throw new ArchiveEnded('Damaged', path);
        await write(chunk);
      },
    });
    try {
      await entry.getData(target, {
        password: password ?? undefined,
        checkCrc32: true,
        checkOverlappingEntry: true,
      });
    } catch (cause) {
      throw this.endOf(cause, entry, path);
    }
    if (left !== 0) throw new ArchiveEnded('Damaged', path);
  }

  private endOf(cause: unknown, entry: Entry, path: string): Error {
    if (cause instanceof ArchiveEnded || cause instanceof Ended) return cause;
    const text = cause instanceof Error ? cause.message : '';
    if (text === ERR_ENCRYPTED) return new ArchiveEnded('NeedsPassword', path);
    const reason: ArchiveFailure = UNSUPPORTED.includes(text)
      ? 'Unsupported'
      : // The old encryption lets one wrong password in 256 through; the checksum finds it.
        text === ERR_INVALID_PASSWORD || (entry.zipCrypto && DAMAGED.includes(text))
        ? 'WrongPassword'
        : 'Damaged';
    if (reason === 'Damaged') console.warn('A file in a zip could not be unpacked.', text);
    return new ArchiveEnded(reason, path);
  }

  private async pack(m: Message<'pack'>, sinks: RewritableSink[]) {
    const old = m.into && (await this.copyOf(m, m.into.zip, sinks));
    const names = new FolderNames();
    for (const top of old?.tops ?? []) names.free(top, 'folder');
    const leftOut: LeftOut[] = [];
    const found = await this.look(m, leftOut, names);
    // Whoever deletes the files after this must have all of them in the zip.
    if (leftOut[0]) throw new ArchiveEnded(leftOut[0].reason, leftOut[0].path);
    const size = found.reduce((sum, { item }) => sum + (item.kind === 'file' ? item.size : 0), 0);
    if (m.maxBytes !== null && size + 2 * (old?.file.size ?? 0) > m.maxBytes)
      throw new ArchiveEnded('TooLarge');
    const sink = await this.openSink(m.sink, sinks);
    const zip = new ZipWriter(
      new WritableStream<Uint8Array>({ write: (chunk) => saving(() => sink.write(chunk)) }),
      { password: m.password ?? undefined, encryptionStrength: 3 },
    );
    if (old)
      await zip.appendZip(new BlobReader(old.file), {
        readerOptions: { filenameValidation: 'tolerant' },
      });
    let done = 0;
    const progress = this.progress(m.job, size);
    for (const { path, item } of found) {
      const lastModDate = item.modified > 0 ? new Date(item.modified) : undefined;
      if (item.kind === 'folder') {
        await zip.add(`${path}/`, null, { directory: true, lastModDate, password: undefined });
        continue;
      }
      await this.addFile(m, zip, path, item, lastModDate, (bytes) => progress(done + bytes));
      done += item.size;
    }
    await zip.close(old?.comment);
    const file = await this.commit(m.job, sink, sinks);
    const made = await new ZipReader(new BlobReader(file)).getEntries({
      filenameValidation: 'tolerant',
    });
    if (made.length !== found.length + (old?.count ?? 0)) throw new ArchiveEnded('SaveFailed');
    this.deps.post({ type: 'packed', job: m.job, file });
  }

  private async addFile(
    m: Message<'pack'>,
    zip: ZipWriter<unknown>,
    path: string,
    { revision, hash, size }: ZipItem,
    lastModDate: Date | undefined,
    progress: (bytesDone: number) => void,
  ) {
    // Without them there is nothing to check the bytes against.
    if (revision === null || hash === null) throw new ArchiveEnded('HashMismatch', path);
    const source = { kind: 'revision', id: revision, shareId: m.shareId } as const;
    const pipe = new TransformStream<Uint8Array, Uint8Array>();
    const input = pipe.writable.getWriter();
    const read = async () => {
      try {
        await this.reader.read(
          { source, size, hash },
          {
            // A copy: the reader fills the same block again.
            write: (block) => input.write(block.slice()),
            progress,
            cancelled: () => !this.running.has(m.job),
          },
        );
        await input.close();
      } catch (cause) {
        await input.abort(cause).catch(() => undefined);
        throw cause;
      }
    };
    const added = zip.add(
      path,
      { readable: pipe.readable, size },
      { lastModDate, level: STORED.test(path) ? 0 : 6 },
    );
    const [reading, adding] = await Promise.allSettled([read(), added]);
    for (const end of [reading, adding]) {
      if (end.status === 'fulfilled') continue;
      const { reason } = end as { reason: unknown };
      throw reason instanceof Ended ? new ArchiveEnded(reason.reason, path) : reason;
    }
  }

  /** The zip that gets more files: all of it, checked like a download, since every byte of it goes into the new one. */
  private async copyOf(
    m: Message<'pack'>,
    { source, size, hash }: RemoteZip,
    sinks: RewritableSink[],
  ) {
    const { copy } = m.into as NonNullable<typeof m.into>;
    if (m.maxBytes !== null && 2 * size > m.maxBytes) throw new ArchiveEnded('TooLarge');
    const sink = await this.openSink(copy, sinks);
    await this.reader.read(
      { source, size, hash },
      {
        write: (block) => sink.write(block),
        progress: () => undefined,
        cancelled: () => !this.running.has(m.job),
      },
    );
    const file = await this.commit(m.job, sink, sinks);
    const zip = new ZipReader(new BlobReader(file));
    const listed = await this.entriesOf(zip);
    const locked = listed
      .flatMap(({ entry, path }) => (isFile(entry) && entry.encrypted ? { entry, path } : []))
      // An empty file proves little: its checksum is the same with every password.
      .sort(
        (a, b) =>
          Number(a.entry.uncompressedSize === 0) - Number(b.entry.uncompressedSize === 0) ||
          a.entry.compressedSize - b.entry.compressedSize,
      )[0];
    if (locked) {
      if (!m.password) throw new ArchiveEnded('NeedsPassword');
      // One zip has one password. Read whole: the short check at its start lets some wrong ones through.
      await this.extract(m.job, locked.entry, locked.path, m.password, async () => undefined);
    }
    const tops = new Set(listed.map(({ path }) => path.split('/', 1)[0] as string));
    return { file, tops, count: listed.length, comment: zip.comment };
  }

  private open(job: string, { source, size }: RemoteZip) {
    return new ZipReader(
      new RemoteReader(this.deps.api, source, size, () => !this.running.has(job)),
    );
  }

  private async entriesOf(zip: ZipReader<unknown>): Promise<Listed[]> {
    const paths = new EntryPaths();
    const listed: Listed[] = [];
    try {
      // `EntryPaths` makes the names safe, so none has to be refused.
      const entries = zip.getEntriesGenerator({ filenameValidation: 'tolerant', decodeText });
      for await (const entry of entries) {
        const path = paths.of(entry.filename, entry.directory);
        if (path === null || listed.length >= MAX_ENTRIES) throw new ArchiveEnded('Unsupported');
        listed.push({ entry, path });
      }
    } catch (cause) {
      if (cause instanceof ArchiveEnded || cause instanceof Ended) throw cause;
      const text = cause instanceof Error ? cause.message : '';
      console.warn('The list of a zip could not be read.', text);
      throw new ArchiveEnded(UNSUPPORTED.includes(text) ? 'Unsupported' : 'NotAZip');
    }
    return listed;
  }

  private async openSink(spec: Message<'unzip'>['sink'], sinks: RewritableSink[]) {
    const sink = await saving(() => this.deps.openSink(spec));
    sinks.push(sink);
    return sink;
  }

  private async commit(job: string, sink: RewritableSink, sinks: RewritableSink[]): Promise<File> {
    this.assertRunning(job);
    const file = await saving(() => sink.commit());
    // Cancelled meanwhile: the page waits for nothing any more, so the file goes here.
    this.assertRunning(job);
    sinks.splice(sinks.indexOf(sink), 1);
    if (file === null) throw new ArchiveEnded('SaveFailed');
    return file;
  }

  private progress(job: string, size: number) {
    return throttled((bytesDone) =>
      this.deps.post({ type: 'archiveProgress', job, bytesDone, size }),
    );
  }

  private assertRunning(job: string) {
    if (!this.running.has(job)) throw new ArchiveEnded('Cancelled');
  }
}
