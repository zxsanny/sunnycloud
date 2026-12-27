import { zipSync, type Zippable } from 'fflate';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { NodeView } from '$lib/api';
import { ContentServer, fileHashOf } from '../../../../tests/support/contentServer';
import { MIB, patternBytes } from '../../../../tests/support/files';
import { json } from '../../../../tests/support/http';
import { inProcessWorker, pageApi } from '../../../../tests/support/inProcessWorker';
import { makeNode, type Node } from '../../../../tests/support/treeServer';
import type { UploadServer } from '../../../../tests/support/uploadServer';
import { TransferService, zipItemOf, type RemoteZip, type ZipEntry } from '..';
import type { RewritableSink } from '../download';
import { memorySink } from '../sinks';
import { EntryPaths } from './paths';
import { AES_7ZIP, OLD_ZIP, PASSWORD } from './fixtures/protected';

const text = (value: string) => new TextEncoder().encode(value);
const go = () => new AbortController().signal;

/** A server with files, folders and zips, and the service that opens and makes zips. */
function setup() {
  const content = new ContentServer();
  const nodes: Node[] = [];
  const sinks: { discarded: boolean }[] = [];
  const fetch = async (request: Request): Promise<Response> => {
    const parent = /\/nodes\/([^/]+)\/children$/.exec(new URL(request.url).pathname)?.[1];
    if (parent === undefined) return content.fetch(request);
    return json({ items: nodes.filter((node) => node.parent_id === parent), next: null });
  };
  const server = { fetch } as unknown as UploadServer;
  const worker = inProcessWorker(server, async (): Promise<RewritableSink> => {
    const sink = memorySink();
    const seen = { discarded: false };
    sinks.push(seen);
    return {
      ...sink,
      // The Worker's place for the bytes copies them, as OPFS does.
      write: (block) => sink.write(block.slice()),
      discard: async () => void (seen.discarded = true),
    };
  });
  const { archives } = new TransferService({ api: pageApi(server), connect: worker.connect });
  const add = (partial: Partial<Node> & Pick<Node, 'name' | 'kind'>, parent?: Node) => {
    const node = makeNode({ ...partial, parent_id: parent?.node_id ?? null });
    nodes.push(node);
    return node;
  };
  const file = (name: string, bytes: Uint8Array, parent?: Node) => {
    const size = bytes.length;
    const node = add({ name, kind: 'file', size, content_hash: fileHashOf(bytes) }, parent);
    node.current_revision = `rev-${node.node_id}`;
    content.files.set(node.node_id, { name, bytes });
    return node;
  };
  const remote = (bytes: Uint8Array): RemoteZip => {
    const node = file('some.zip', bytes);
    return {
      source: { kind: 'revision', id: node.current_revision as string, shareId: null },
      size: bytes.length,
      hash: node.content_hash as string,
    };
  };
  const list = async (zip: RemoteZip): Promise<ZipEntry[]> => {
    const listed = await archives.list(zip, go());
    if (!listed.ok) throw new Error(listed.reason);
    return listed.value;
  };
  /** The text of each file in the zip, by its path. */
  const read = async (zip: RemoteZip, password: string | null = null) => {
    const entries = (await list(zip)).map(({ at }) => at);
    const made = await archives.unzip({ zip, entries, password }, go());
    if (!made.ok) return made;
    const files = made.value.value.files.map(
      async ({ file, relativePath }) => [relativePath, await file.text()] as const,
    );
    return Object.fromEntries(await Promise.all(files)) as Record<string, string>;
  };
  const pack = (items: Node[], password: string | null = null, into: RemoteZip | null = null) =>
    archives.pack(
      { items: (items as NodeView[]).map(zipItemOf), shareId: null, password, into },
      go(),
    );
  const packed = async (...args: Parameters<typeof pack>) => {
    const made = await pack(...args);
    if (!made.ok) throw new Error(`${made.reason} ${made.path}`);
    return new Uint8Array(await made.value.value.arrayBuffer());
  };
  return { archives, content, sinks, add, file, remote, list, read, pack, packed };
}

const fromBase64 = (value: string) => new Uint8Array(Buffer.from(value, 'base64'));
const zipOf = (files: Zippable) => zipSync(files, { level: 6 });

afterEach(() => vi.restoreAllMocks());

describe('opening a zip (AZ-4933)', () => {
  it('lists it and takes one file out without reading the rest', async () => {
    // Arrange
    const { archives, content, remote, list } = setup();
    const large = patternBytes(12 * MIB);
    const zip = remote(
      zipSync({ 'big.bin': [large, { level: 0 }], 'docs/note.txt': text('just this') }),
    );

    // Act
    const entries = await list(zip);
    const note = entries.find(({ path }) => path === 'docs/note.txt') as ZipEntry;
    const made = await archives.unzip({ zip, entries: [note.at], password: null }, go());

    // Assert
    expect(entries.map(({ path, size }) => [path, size])).toEqual([
      ['big.bin', 12 * MIB],
      ['docs/note.txt', 9],
    ]);
    expect(made.ok && (await made.value.value.files[0]?.file.text())).toBe('just this');
    const asked = content.requests.map(({ range }) => /(\d+)-(\d+)/.exec(range ?? '') ?? []);
    const bytes = asked.reduce((sum, [, from, to]) => sum + Number(to) - Number(from) + 1, 0);
    expect(bytes).toBeLessThan(9 * MIB);
  });

  it('opens the protected zips of other programs, and refuses a wrong password', async () => {
    // Arrange
    const { remote, read } = setup();
    vi.spyOn(console, 'warn').mockImplementation(() => {});

    for (const made of [AES_7ZIP, OLD_ZIP]) {
      const zip = remote(fromBase64(made));

      // Act
      const right = await read(zip, PASSWORD);
      const none = await read(zip);
      const wrong = await read(zip, 'something else');

      // Assert
      expect(right).toEqual({ 'docs/a.txt': 'hello from the zip\n', 'b.txt': 'second\n' });
      expect(none).toMatchObject({ ok: false, reason: 'NeedsPassword' });
      expect(wrong).toMatchObject({ ok: false, reason: 'WrongPassword' });
    }
  });

  it('keeps every name inside the folder and gives no two files one path', async () => {
    // Arrange
    const { remote, read } = setup();
    const zip = remote(
      zipOf({
        '../../evil.txt': text('1'),
        '/etc/passwd': text('2'),
        'C:\\windows\\x.txt': text('3'),
        'a/Same.txt': text('4'),
        'a/same.txt': text('5'),
        'photo\u202egpj.exe': text('6'),
      }),
    );

    // Act
    const files = await read(zip);

    // Assert
    expect(files).toEqual({
      '__/__/evil.txt': '1',
      'etc/passwd': '2',
      'C:/windows/x.txt': '3',
      'a/Same.txt': '4',
      'a/same (2).txt': '5',
      'photo_gpj.exe': '6',
    });
  });

  it('numbers twenty thousand equal names without counting from the start each time', () => {
    // Arrange
    const paths = new EntryPaths();

    // Act
    const started = performance.now();
    let last: string | null = '';
    for (let count = 0; count < 20_000; count += 1) last = paths.of('a.txt', false);

    // Assert
    expect(last).toBe('a (20000).txt');
    expect(performance.now() - started).toBeLessThan(3000);
  });

  it('gives no file of a zip that is damaged or lies about a size', async () => {
    // Arrange
    const { remote, read, sinks } = setup();
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const bytes = zipSync({ 'a.txt': [text('some words'), { level: 0 }] });
    const changed = bytes.slice();
    // The first byte of the content: 30 bytes of header, then the name.
    changed[35] = 'X'.charCodeAt(0);
    const bomb = zipSync({ 'b.txt': [patternBytes(MIB), { level: 9 }] });
    const view = new DataView(bomb.buffer, bomb.byteOffset);
    const directory = view.getUint32(bomb.length - 6, true);
    view.setUint32(22, 5, true);
    view.setUint32(directory + 24, 5, true);

    // Act
    const damaged = await read(remote(changed));
    const lying = await read(remote(bomb));
    const cut = setup();
    const notAZip = await cut.archives.list(cut.remote(bytes.slice(0, 60)), go());

    // Assert
    expect(damaged).toMatchObject({ ok: false, reason: 'Damaged', path: 'a.txt' });
    expect(lying).toMatchObject({ ok: false, reason: 'Damaged', path: 'b.txt' });
    expect(notAZip).toMatchObject({ ok: false, reason: 'NotAZip' });
    expect(sinks.map(({ discarded }) => discarded)).toEqual([true, true]);
  });
});

describe('making a zip (AZ-4934)', () => {
  it('packs files and folders so that they come out the same', async () => {
    // Arrange
    const { add, file, remote, packed, read, list } = setup();
    const trip = add({ name: 'Trip', kind: 'folder' });
    add({ name: 'Empty', kind: 'folder' }, trip);
    const inside = file('list.txt', text('words '.repeat(1000)), trip);
    const beside = file('pic.jpg', patternBytes(3 * MIB));

    // Act
    const made = await packed([trip, beside]);

    // Assert
    const zip = remote(made);
    expect((await list(zip)).map(({ path, folder }) => [path, folder])).toEqual([
      ['pic.jpg', false],
      ['Trip', true],
      ['Trip/list.txt', false],
      ['Trip/Empty', true],
    ]);
    expect(await read(zip)).toMatchObject({ 'Trip/list.txt': 'words '.repeat(1000) });
    expect(made.length).toBeLessThan(3 * MIB + (inside.size as number));
  });

  it('protects every file with AES-256 and never writes the old encryption', async () => {
    // Arrange
    const { file, remote, packed, read, list } = setup();
    const secret = file('secret.txt', text('the plan'));

    // Act
    const made = await packed([secret], PASSWORD);

    // Assert: method 99 is AES; its extra field (0x9901) ends with the strength, 3 for 256 bits.
    const view = new DataView(made.buffer);
    expect(view.getUint16(8, true)).toBe(99);
    const extra = made.findIndex(
      (_, at) => at + 1 < made.length && view.getUint16(at, true) === 0x9901,
    );
    expect(view.getUint8(extra + 8)).toBe(3);
    expect(Buffer.from(made).includes('the plan')).toBe(false);
    const zip = remote(made);
    expect((await list(zip))[0]?.encrypted).toBe(true);
    expect(await read(zip, PASSWORD)).toEqual({ 'secret.txt': 'the plan' });
  });

  it('adds to a zip and keeps what is in it, also a file of the same name', async () => {
    // Arrange
    const { file, remote, packed, read } = setup();
    const old = remote(zipOf({ 'a.txt': text('old'), 'docs/b.txt': text('kept') }));

    // Act
    const made = await packed([file('a.txt', text('new'))], null, old);

    // Assert
    expect(await read(remote(made))).toEqual({
      'a.txt': 'old',
      'docs/b.txt': 'kept',
      'a (2).txt': 'new',
    });
  });

  it('adds to a protected zip only with its password', async () => {
    // Arrange
    const { file, remote, pack, packed, read, list } = setup();
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const old = remote(fromBase64(AES_7ZIP));
    const more = file('more.txt', text('more'));

    // Act
    const none = await pack([more], '', old);
    const wrong = await pack([more], 'something else', old);
    const zip = remote(await packed([more], PASSWORD, old));

    // Assert
    expect(none).toMatchObject({ ok: false, reason: 'NeedsPassword' });
    expect(wrong).toMatchObject({ ok: false, reason: 'WrongPassword' });
    expect(await read(zip, PASSWORD)).toMatchObject({ 'b.txt': 'second\n', 'more.txt': 'more' });
    const files = (await list(zip)).filter(({ folder }) => !folder);
    expect(files.every(({ encrypted }) => encrypted)).toBe(true);
  });

  it('makes no zip when one of the files cannot be read', async () => {
    // Arrange
    const { content, file, pack, sinks } = setup();
    const good = file('good.txt', text('good'));
    const bad = file('bad.txt', text('bad'));
    content.files.delete(bad.node_id);

    // Act
    const made = await pack([good, bad]);

    // Assert
    expect(made).toEqual({ ok: false, reason: 'NotFound', path: 'bad.txt' });
    expect(sinks.map(({ discarded }) => discarded)).toEqual([true]);
  });
});
