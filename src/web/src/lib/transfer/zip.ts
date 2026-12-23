import type { RewritableSink, Sink } from './download';

/**
 * A zip file written as it grows, with no compression: photos, videos and office files do not get smaller, and the zip
 * must keep pace with the download. The size and checksum of an entry stand in front of it. The zip64 fields appear only where a value needs them; `limits` lets a test reach that case.
 */

const LOCAL = 0x04034b50;
const CENTRAL = 0x02014b50;
const END = 0x06054b50;
const END_64 = 0x06064b50;
const LOCATOR_64 = 0x07064b50;
/** The names are UTF-8. */
const FLAGS = 0x0800;
const VERSION = 20;
const VERSION_64 = 45;
/** The entry was made on Unix, so that the modes below count. */
const MADE_BY_UNIX = 3 << 8;
const FILE_MODE = 0o100644;
const FOLDER_MODE = 0o040755;
const FOLDER_BIT = 0x10;
const COPY_BYTES = 4 * 1024 * 1024;

/** Where the checksum stands in the header in front of an entry. */
const CRC_AT = 14;

const FULL = { u16: 0xffff, u32: 0xffffffff };

interface Entry {
  name: Uint8Array;
  folder: boolean;
  size: number;
  crc: number;
  modified: Date;
  offset: number;
}

const CRC_TABLE = Uint32Array.from({ length: 256 }, (_, start) => {
  let value = start;
  for (let bit = 0; bit < 8; bit += 1) value = value & 1 ? (value >>> 1) ^ 0xedb88320 : value >>> 1;
  return value >>> 0;
});

/** The checksum of `bytes` after those that gave `crc`; it starts from 0. */
export function crc32(bytes: Uint8Array, crc = 0): number {
  let value = ~crc;
  for (let at = 0; at < bytes.length; at += 1)
    value = (CRC_TABLE[(value ^ (bytes[at] as number)) & 0xff] as number) ^ (value >>> 8);
  return ~value >>> 0;
}

/** Little-endian fields, one after the other. */
class Fields {
  private readonly bytes: number[] = [];
  u16(value: number) {
    this.bytes.push(value & 0xff, (value >>> 8) & 0xff);
    return this;
  }
  u32(value: number) {
    return this.u16(value & 0xffff).u16(Math.floor(value / 0x10000) & 0xffff);
  }
  u64(value: number) {
    return this.u32(value % 0x100000000).u32(Math.floor(value / 0x100000000));
  }
  raw(more: Uint8Array) {
    for (const byte of more) this.bytes.push(byte);
    return this;
  }
  get length() {
    return this.bytes.length;
  }
  done(): Uint8Array {
    return Uint8Array.from(this.bytes);
  }
}

/** Local time in steps of two seconds, from 1980 on: all that the first version of the format knew. */
function dosTime(date: Date): { time: number; day: number } {
  const year = date.getFullYear();
  if (!(year >= 1980 && year <= 2107)) return { time: 0, day: (1 << 5) | 1 };
  return {
    time: (date.getHours() << 11) | (date.getMinutes() << 5) | (date.getSeconds() >> 1),
    day: ((year - 1980) << 9) | ((date.getMonth() + 1) << 5) | date.getDate(),
  };
}

/** The exact time in UTC (field 0x5455), which newer programs prefer. */
function exactTime(extra: Fields, date: Date) {
  const seconds = Math.floor(date.getTime() / 1000);
  if (seconds >= 0 && seconds <= 0x7fffffff)
    extra.u16(0x5455).u16(5).raw(Uint8Array.of(1)).u32(seconds);
}

export class ZipWriter {
  protected readonly entries: Entry[] = [];
  protected offset = 0;
  /** Entries are written one after the other, whoever calls first. */
  private turn: Promise<unknown> = Promise.resolve();

  constructor(
    private readonly sink: Sink,
    private readonly limits = FULL,
  ) {}

  /** `path` uses `/`; the caller made each part of it a harmless name. */
  addFolder(path: string, modified: Date): Promise<void> {
    return this.inTurn(async () => {
      await this.begin(`${path}/`, true, 0, 0, modified);
    });
  }

  addFile(path: string, content: Blob, crc: number, modified: Date): Promise<void> {
    return this.inTurn(async () => {
      await this.begin(path, false, content.size, crc, modified);
      for (let at = 0; at < content.size; at += COPY_BYTES)
        await this.write(new Uint8Array(await content.slice(at, at + COPY_BYTES).arrayBuffer()));
    });
  }

  finish(): Promise<File | null> {
    return this.inTurn(async () => {
      const start = this.offset;
      for (const entry of this.entries) await this.write(this.centralOf(entry));
      await this.write(this.endOf(start, this.offset - start));
      return this.sink.commit();
    });
  }

  /** Waits for nothing: what is still being written fails. */
  discard(): Promise<void> {
    return this.sink.discard();
  }

  protected inTurn<T>(work: () => Promise<T>): Promise<T> {
    // After a failed write the file is broken: every later call fails with the same cause.
    const mine = this.turn.then(work);
    this.turn = mine;
    mine.catch(() => {});
    return mine;
  }

  protected async write(bytes: Uint8Array) {
    await this.sink.write(bytes);
    this.offset += bytes.length;
  }

  protected async begin(path: string, folder: boolean, size: number, crc: number, modified: Date) {
    const name = new TextEncoder().encode(path);
    const entry = { name, folder, size, crc, modified, offset: this.offset };
    const large = entry.size >= this.limits.u32;
    const extra = new Fields();
    if (large) extra.u16(1).u16(16).u64(entry.size).u64(entry.size);
    exactTime(extra, modified);
    const head = new Fields().u32(LOCAL).u16(large ? VERSION_64 : VERSION);
    this.common(head, entry, large).u16(name.length).u16(extra.length);
    await this.write(head.raw(name).raw(extra.done()).done());
    this.entries.push(entry);
    return entry;
  }

  /** The fields that the local and the central header share. */
  private common(head: Fields, { size, crc, modified }: Entry, large: boolean): Fields {
    const { time, day } = dosTime(modified);
    const shown = large ? FULL.u32 : size;
    return head.u16(FLAGS).u16(0).u16(time).u16(day).u32(crc).u32(shown).u32(shown);
  }

  private centralOf(entry: Entry): Uint8Array {
    const large = entry.size >= this.limits.u32;
    const far = entry.offset >= this.limits.u32;
    const extra = new Fields();
    if (large || far) {
      extra.u16(1).u16((large ? 16 : 0) + (far ? 8 : 0));
      if (large) extra.u64(entry.size).u64(entry.size);
      if (far) extra.u64(entry.offset);
    }
    exactTime(extra, entry.modified);
    const version = large || far ? VERSION_64 : VERSION;
    const head = new Fields()
      .u32(CENTRAL)
      .u16(MADE_BY_UNIX | version)
      .u16(version);
    this.common(head, entry, large).u16(entry.name.length).u16(extra.length);
    head.u16(0).u16(0).u16(0);
    head.u16(entry.folder ? FOLDER_BIT : 0).u16(entry.folder ? FOLDER_MODE : FILE_MODE);
    return head
      .u32(far ? FULL.u32 : entry.offset)
      .raw(entry.name)
      .raw(extra.done())
      .done();
  }

  private endOf(start: number, length: number): Uint8Array {
    const count = this.entries.length;
    const { u16, u32 } = this.limits;
    const end = new Fields();
    const many = count >= u16;
    const long = length >= u32;
    const far = start >= u32;
    if (many || long || far) {
      const at = start + length;
      end
        .u32(END_64)
        .u64(44)
        .u16(MADE_BY_UNIX | VERSION_64)
        .u16(VERSION_64);
      end.u32(0).u32(0).u64(count).u64(count).u64(length).u64(start);
      end.u32(LOCATOR_64).u32(0).u64(at).u32(1);
    }
    const shown = many ? FULL.u16 : count;
    end.u32(END).u16(0).u16(0).u16(shown).u16(shown);
    return end
      .u32(long ? FULL.u32 : length)
      .u32(far ? FULL.u32 : start)
      .u16(0)
      .done();
  }
}

/** A zip whose files are written as they arrive, however large: the checksum goes into the header afterwards. */
export class StreamedZip extends ZipWriter {
  constructor(
    private readonly file: RewritableSink,
    limits = FULL,
  ) {
    super(file, limits);
  }

  /** `fill` writes exactly `size` bytes. When it fails, the zip is as it was before, and the cause is thrown. */
  async addStream(
    path: string,
    size: number,
    modified: Date,
    fill: (write: (bytes: Uint8Array) => Promise<void>) => Promise<void>,
  ): Promise<void> {
    const failed = await this.inTurn(async () => {
      const start = this.offset;
      const count = this.entries.length;
      try {
        const entry = await this.begin(path, false, size, 0, modified);
        await fill(async (bytes) => {
          await this.write(bytes);
          entry.crc = crc32(bytes, entry.crc);
        });
        await this.file.rewrite(start + CRC_AT, new Fields().u32(entry.crc).done());
        return null;
      } catch (cause) {
        await this.file.truncate(start);
        this.offset = start;
        this.entries.length = count;
        return { cause };
      }
    });
    if (failed !== null) throw failed.cause;
  }
}
