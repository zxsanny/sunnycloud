import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { patternBytes } from '../../../tests/support/files';
import { VaultServer, browser, freshStorage } from '../../../tests/support/vault';
import type { NodeView } from '$lib/api';

// AZ-4759: "Download all" with the real vault core and the real engine; Python's zipfile reads the result.
const PASSPHRASE = 'correct horse battery staple wagon';
const SHARE = 'share-1';

type Page = ReturnType<typeof browser>;

const READER = `
import hashlib, json, sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
assert z.testzip() is None
print(json.dumps({i.filename: hashlib.sha256(z.read(i)).hexdigest()[:12] for i in z.infolist()}))
`;

async function unzip(file: Blob | undefined): Promise<Record<string, string>> {
  const folder = mkdtempSync(join(tmpdir(), 'sc-zip-'));
  try {
    writeFileSync(
      join(folder, 'made.zip'),
      new Uint8Array(await (file ?? new Blob()).arrayBuffer()),
    );
    const said = execFileSync('python3', ['-I', '-c', READER, join(folder, 'made.zip')]);
    return JSON.parse(said.toString()) as Record<string, string>;
  } finally {
    rmSync(folder, { recursive: true });
  }
}

async function hashOf(bytes: Uint8Array<ArrayBuffer>): Promise<string> {
  return Buffer.from(await crypto.subtle.digest('SHA-256', bytes))
    .toString('hex')
    .slice(0, 12);
}
const EMPTY = 'e3b0c44298fc';

async function add(page: Page, parent: string, files: File[]) {
  page.store.addFiles(files, parent);
  await vi.waitFor(() => expect(page.store.jobs).toEqual([]), { timeout: 20_000 });
}

async function addFolder(server: VaultServer, page: Page, parent: string, name: string) {
  const sealed = await page.store.sealFolderName(name);
  if (!sealed.ok) throw new Error('the name was not sealed');
  return (await server.api.postNode(parent, sealed.value)).value.node_id;
}

/** A vault with a file at its top, one in a folder, an empty folder, and two files whose names differ by case only. */
async function filled(dialog?: Parameters<typeof browser>[3]) {
  const server = new VaultServer();
  const page = browser(server, freshStorage(), 'account-1', dialog);
  await page.store.startCreate();
  await page.store.create(PASSPHRASE, 'Family');
  page.store.recoveryKeySaved();
  const root = page.store.rootId ?? '';
  const large = patternBytes(3_000_000);
  await add(page, root, [new File([large], 'video.mov'), new File(['one'], 'Notes.txt')]);
  await add(page, root, [new File(['two'], 'notes.txt')]);
  const trips = await addFolder(server, page, root, 'Trips');
  const year = await addFolder(server, page, trips, '2026');
  await addFolder(server, page, root, 'Empty');
  await add(page, year, [new File(['paris'], 'plan.txt')]);
  const text = (value: string) => hashOf(new TextEncoder().encode(value));
  const whole = {
    'video.mov': await hashOf(large),
    'Notes.txt': await text('one'),
    'notes (2).txt': await text('two'),
    'Trips/': EMPTY,
    'Trips/2026/': EMPTY,
    'Trips/2026/plan.txt': await text('paris'),
    'Empty/': EMPTY,
  };
  return { server, page, root, year, whole };
}

const fileIn = (server: VaultServer, parent: string) =>
  server.nodes.find((node) => node.parent_id === parent && node.kind === 'file') as NodeView;

/** Content reads that wait until `release`. */
function held(server: VaultServer) {
  const read = server.api.getContentRange;
  let release = () => {};
  const gate = new Promise<void>((resolve) => (release = resolve));
  let asked = 0;
  server.api.getContentRange = ((...args: Parameters<typeof read>) => {
    asked += 1;
    return (async () => {
      await gate;
      return read(...args);
    })();
  }) as typeof read;
  return { release: () => release(), asked: () => asked };
}

beforeEach(() => localStorage.clear());

describe('the download of a whole vault', () => {
  it('is one zip with every folder and file, whatever folder is open, read in pages', async () => {
    // Arrange
    const { server, page, whole } = await filled();
    server.pageSize = 2;

    // Act
    await page.store.downloadAll();

    // Assert
    expect(page.saved.map(({ name }) => name)).toEqual(['Family.zip']);
    expect(await unzip(page.saved[0]?.file)).toEqual(whole);
    expect(page.store.zip.run).toMatchObject({
      phase: 'saved',
      filesDone: 4,
      files: 4,
      leftOut: [],
    });
    expect(page.store.zip.run?.bytesDone).toBe(page.store.zip.run?.size);
  });

  it('leaves out a damaged file, a vanished one and an unreadable name, and names each', async () => {
    // Arrange
    const { server, page, root, year, whole } = await filled();
    const [video, notes] = server.nodes.filter((node) => node.parent_id === root) as [
      NodeView,
      NodeView,
    ];
    const { bytes } = server.contentOf(video);
    bytes[2_500_000] = (bytes[2_500_000] ?? 0) ^ 1;
    server.contents.delete(notes.current_revision ?? '');
    fileIn(server, year).name = 'x'.repeat(216);

    // Act
    await page.store.downloadAll();

    // Assert
    expect(await unzip(page.saved[0]?.file)).toEqual({
      'notes (2).txt': whole['notes (2).txt'],
      'Trips/': EMPTY,
      'Trips/2026/': EMPTY,
      'Empty/': EMPTY,
    });
    const { leftOut, phase, filesDone, files, bytesDone, size } = page.store.zip.run ?? {};
    expect({ phase, filesDone, files, rest: (size ?? 0) - (bytesDone ?? 0) }).toEqual({
      phase: 'saved',
      filesDone: 1,
      files: 1,
      rest: 0,
    });
    expect([...(leftOut ?? [])].sort((a, b) => a.path.localeCompare(b.path))).toEqual([
      { path: 'A file in Trips/2026', reason: 'Its name was changed or damaged on the server.' },
      { path: 'Notes.txt', reason: 'This item no longer exists.' },
      { path: 'video.mov', reason: 'Changed or damaged on the server.' },
    ]);
  });

  it('goes on after a short loss of the connection, and saves nothing after a long one', async () => {
    // Arrange
    const { server, page, whole } = await filled();
    server.lostReads = 3;

    // Act
    await page.store.downloadAll();
    const short = { entries: await unzip(page.saved[0]?.file), run: page.store.zip.run?.phase };
    page.store.zip.dismiss();
    server.lostReads = 1000;
    await page.store.downloadAll();

    // Assert
    expect(short).toEqual({ entries: whole, run: 'saved' });
    expect(page.saved).toHaveLength(1);
    expect(page.store.zip.run).toMatchObject({
      phase: 'failed',
      error: 'The connection was lost.',
    });
  });

  it('works for a person who may only view a shared vault, through the share, until the share ends', async () => {
    // Arrange
    const { server, whole } = await filled();
    server.shares.push({ share_id: SHARE, role: 'viewer', owner_name: 'Olena' });
    const member = browser(server, freshStorage(), 'account-2');
    await member.store.load(null, SHARE);
    await member.store.unlock(PASSPHRASE, 'passphrase');
    server.readsThrough = [];

    // Act
    await member.store.downloadAll();
    const through = new Set(server.readsThrough);
    member.store.zip.dismiss();
    server.shares = [];
    await member.store.downloadAll();

    // Assert
    expect(await unzip(member.saved[0]?.file)).toEqual(whole);
    expect([...through]).toEqual([SHARE]);
    expect(member.saved).toHaveLength(1);
    expect(member.store.zip.run).toMatchObject({
      phase: 'failed',
      error: 'This vault is not shared with you any more.',
    });
  });
});

/** A save dialog whose file counts what was done to it. */
function dialog() {
  const done = { written: 0, committed: 0, discarded: 0, removed: 0 };
  const handle = {
    getFile: () => Promise.resolve(new File([], 'Family.zip')),
    remove: () => {
      done.removed += 1;
      return Promise.resolve();
    },
  } as unknown as FileSystemFileHandle;
  return {
    done,
    pick: vi.fn<(name: string) => Promise<FileSystemFileHandle>>(() => Promise.resolve(handle)),
    open: () =>
      Promise.resolve({
        write: (block: Uint8Array) => {
          done.written += block.length;
          return Promise.resolve();
        },
        commit: () => {
          done.committed += 1;
          return Promise.resolve(null);
        },
        discard: () => {
          done.discarded += 1;
          return Promise.resolve();
        },
      }),
  };
}

describe('a download of a whole vault that is given up', () => {
  it('asks where to save before anything else, and a closed dialog ends it without a word', async () => {
    // Arrange
    const place = dialog();
    const { server, page } = await filled(place);
    const listed = vi.spyOn(server.api, 'getNodeChildren');
    place.pick.mockImplementationOnce(() => {
      expect(listed).not.toHaveBeenCalled();
      return Promise.reject(new DOMException('closed', 'AbortError'));
    });

    // Act
    await page.store.downloadAll();

    // Assert
    expect(place.pick).toHaveBeenCalledWith('Family.zip');
    expect(page.store.zip.run).toBeNull();
    expect(listed).not.toHaveBeenCalled();
  });

  it('keeps nothing when the person cancels, and can start again', async () => {
    // Arrange
    const place = dialog();
    const { server, page } = await filled(place);
    const reads = held(server);
    const first = page.store.downloadAll();
    await vi.waitFor(() => expect(reads.asked()).toBe(4));

    // Act
    const during = page.store.zip.run?.phase;
    await page.store.zip.cancel();
    reads.release();
    await first;
    const after = { run: page.store.zip.run, ...place.done };
    await page.store.downloadAll();

    // Assert
    expect(during).toBe('running');
    expect(after).toMatchObject({ run: null, committed: 0, discarded: 1 });
    expect(place.done.committed).toBe(1);
    expect(page.store.zip.run?.phase).toBe('saved');
    expect(page.store.zip.run?.filesDone).toBe(4);
  });

  it('ends with the lock, which says so and removes the empty file', async () => {
    // Arrange
    const place = dialog();
    const { server, page } = await filled(place);
    const reads = held(server);
    const running = page.store.downloadAll();
    await vi.waitFor(() => expect(reads.asked()).toBe(4));

    // Act
    page.store.lock();
    await running;
    page.store.lock();
    const locked = { run: page.store.zip.run, cutOff: page.store.zipCutOff };
    await page.store.unlock(PASSPHRASE, 'passphrase');

    // Assert
    expect(locked).toEqual({ run: null, cutOff: true });
    await vi.waitFor(() => expect(place.done.removed).toBe(1));
    expect(place.done.committed).toBe(0);
    expect(page.store.zipCutOff).toBe(false);
  });
});
