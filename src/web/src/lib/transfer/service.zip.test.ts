import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { NodeView } from '$lib/api';
import { ContentServer, fileHashOf } from '../../../tests/support/contentServer';
import { MIB, patternBytes } from '../../../tests/support/files';
import { json, problem } from '../../../tests/support/http';
import { inProcessWorker, pageApi } from '../../../tests/support/inProcessWorker';
import { MemorySink } from '../../../tests/support/memorySink';
import { makeNode, type Node } from '../../../tests/support/treeServer';
import type { UploadServer } from '../../../tests/support/uploadServer';
import { TransferService, type DownloadEnv } from '.';

const SHARE = '0190aaaa-0000-7000-8000-00000000e001';

// Python's zipfile shares no code with the writer and checks every checksum.
const READER = `
import json, sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
assert z.testzip() is None
print(json.dumps({i.filename: i.file_size for i in z.infolist()}))
`;

function unpack(bytes: Uint8Array): Record<string, number> {
  const folder = mkdtempSync(join(tmpdir(), 'sc-zip-'));
  try {
    writeFileSync(join(folder, 'made.zip'), bytes);
    return JSON.parse(
      execFileSync('python3', ['-I', '-c', READER, join(folder, 'made.zip')]).toString(),
    ) as Record<string, number>;
  } finally {
    rmSync(folder, { recursive: true });
  }
}

/** A folder server on top of the content server; `answer` may take a request over. */
function setup(options: { picker?: 'chosen' | 'cancelled'; hashVerifyMax?: number } = {}) {
  const content = new ContentServer();
  const nodes: Node[] = [];
  const paths: string[] = [];
  const hooks: { answer?: (path: string) => Response | Promise<Response> | undefined } = {};
  const fetch = async (request: Request): Promise<Response> => {
    const { pathname, searchParams } = new URL(request.url);
    paths.push(pathname);
    const forced = hooks.answer?.(pathname);
    if (forced !== undefined) return forced;
    const parent = /\/nodes\/([^/]+)\/children$/.exec(pathname)?.[1];
    if (parent === undefined) return content.fetch(request);
    // One entry a page, so that a listing always takes several.
    const all = nodes.filter((node) => node.parent_id === parent);
    const at = Number(searchParams.get('after')?.slice(2) ?? 0);
    return json({ items: all.slice(at, at + 1), next: at + 1 < all.length ? `c:${at + 1}` : null });
  };
  const server = { fetch } as unknown as UploadServer;
  const sinks: MemorySink[] = [];
  const worker = inProcessWorker(server, async () => {
    const sink = new MemorySink();
    sinks.push(sink);
    return sink;
  });
  const saved: string[] = [];
  const env: DownloadEnv = {
    pickFile:
      options.picker &&
      (async () => {
        if (options.picker === 'cancelled') throw new DOMException('closed', 'AbortError');
        return {} as FileSystemFileHandle;
      }),
    opfsVerified: () => true,
    freeStorage: () => Promise.resolve(null),
    saveFile: (_, name) => saved.push(name),
  };
  const service = new TransferService({
    api: pageApi(server),
    connect: worker.connect,
    download: env,
    hashVerifyMax: options.hashVerifyMax,
  });
  const add = (partial: Partial<Node> & Pick<Node, 'name' | 'kind'>, parent?: Node) => {
    const node = makeNode({ ...partial, parent_id: parent?.node_id ?? null });
    nodes.push(node);
    return node;
  };
  const folder = (name: string, parent?: Node) => add({ name, kind: 'folder' }, parent);
  const file = (name: string, size: number, parent?: Node) => {
    const bytes = patternBytes(size);
    const node = add({ name, kind: 'file', size, content_hash: fileHashOf(bytes) }, parent);
    node.current_revision = `rev-${node.node_id}`;
    content.files.set(node.node_id, { name, bytes });
    return node;
  };
  const download = (items: Node[], shareId: string | null = null) =>
    service.downloadItems(items as NodeView[], shareId);
  return { content, hooks, paths, service, sinks, saved, worker, add, folder, file, download };
}

afterEach(() => vi.restoreAllMocks());

describe('downloading folders and several items as one zip (AZ-4762)', () => {
  it('puts files and whole folders into it, each where it was', async () => {
    // Arrange
    const { folder, file, download, service, sinks } = setup({ picker: 'chosen' });
    const trips = folder('Trips');
    const rome = folder('Rome', trips);
    folder('Empty', trips);
    file('map.pdf', 3 * MIB, rome);
    file('list.txt', 10, trips);
    const notes = file('notes.txt', 5);

    // Act
    const outcome = await download([trips, notes]);

    // Assert
    expect(outcome).toEqual({ kind: 'VerifiedSaved' });
    expect(unpack(sinks[0]?.bytes as Uint8Array)).toEqual({
      'Trips/': 0,
      'Trips/Rome/': 0,
      'Trips/Rome/map.pdf': 3 * MIB,
      'Trips/Empty/': 0,
      'Trips/list.txt': 10,
      'notes.txt': 5,
    });
    expect(service.jobs[0]?.name).toMatch(/^sunnycloud \d{4}-\d\d-\d\d\.zip$/);
    expect(service.jobs[0]).toMatchObject({ state: 'done', files: { done: 3, total: 3 } });
  });

  it('downloads one file as it is, and one folder under its own name', async () => {
    // Arrange
    const { folder, file, download, service, saved } = setup();
    const only = file('photo.jpg', 7);
    const trips = folder('Trips');

    // Act
    await download([only]);
    await download([trips]);

    // Assert
    expect(saved).toEqual(['photo.jpg', 'Trips.zip']);
    expect(service.jobs.map((job) => job.outcome?.kind)).toEqual([
      'VerifiedSaved',
      'VerifiedSaved',
    ]);
  });

  it('reads everything of a received share through the share', async () => {
    // Arrange
    const { folder, file, download, paths } = setup({ picker: 'chosen' });
    const trips = folder('Trips');
    file('a.txt', 3, trips);

    // Act
    await download([trips], SHARE);

    // Assert
    expect(paths.length).toBeGreaterThan(1);
    expect(paths.filter((path) => !path.includes(`/received-shares/${SHARE}/`))).toEqual([]);
  });

  it('leaves out and names what cannot be read, and does not call the zip verified', async () => {
    // Arrange
    const { content, hooks, add, folder, file, download, service, sinks } = setup({
      picker: 'chosen',
    });
    const trips = folder('Trips');
    const changed = file('changed.txt', 20, trips);
    changed.content_hash = 'b'.repeat(64);
    const asleep = file('asleep.txt', 20, trips);
    const gone = file('gone.txt', 20, trips);
    content.files.delete(gone.node_id);
    add({ name: 'Safe', kind: 'folder', vault: true }, trips);
    file('good.txt', 4, trips);
    hooks.answer = (path) =>
      path.includes(`rev-${asleep.node_id}`)
        ? problem(503, 'unavailable', { reason: 'holders_offline' })
        : undefined;

    // Act
    const outcome = await download([trips]);

    // Assert
    expect(outcome).toEqual({ kind: 'SavedPartly' });
    expect(unpack(sinks[0]?.bytes as Uint8Array)).toEqual({ 'Trips/': 0, 'Trips/good.txt': 4 });
    expect(service.jobs[0]?.leftOut).toEqual([
      { path: 'Trips/Safe', reason: 'Vault' },
      { path: 'Trips/changed.txt', reason: 'HashMismatch' },
      { path: 'Trips/asleep.txt', reason: 'HoldersOffline' },
      { path: 'Trips/gone.txt', reason: 'NotFound' },
    ]);
  });

  it('keeps no zip when nothing at all could be read', async () => {
    // Arrange
    const { content, file, download, sinks } = setup({ picker: 'chosen' });
    const items = [file('a.txt', 3), file('b.txt', 3)];
    content.files.clear();

    // Act
    const outcome = await download(items);

    // Assert
    expect(outcome).toEqual({ kind: 'Failed', reason: 'NothingSaved' });
    expect(sinks[0]).toMatchObject({ discarded: true, committed: false });
  });

  it('goes on after a connection that was lost for a moment', async () => {
    // Arrange
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { content, hooks, file, download, sinks } = setup({ picker: 'chosen' });
    const items = [file('a.bin', 5 * MIB), file('b.txt', 3)];
    content.fault = { cutAfter: 3 * MIB };
    let reads = 0;
    hooks.answer = (path) => {
      if (path.endsWith('/content') && (reads += 1) === 2) content.fault = {};
      return undefined;
    };

    // Act
    const outcome = await download(items);

    // Assert
    expect(outcome).toEqual({ kind: 'VerifiedSaved' });
    expect(unpack(sinks[0]?.bytes as Uint8Array)).toEqual({ 'a.bin': 5 * MIB, 'b.txt': 3 });
  });

  it('keeps no zip when the connection stays lost', async () => {
    // Arrange
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { content, file, download, sinks } = setup({ picker: 'chosen' });
    const items = [file('a.txt', 3), file('b.txt', 3)];
    content.fault = { cutAfter: 0 };

    // Act
    const outcome = await download(items);

    // Assert
    expect(outcome).toEqual({ kind: 'Failed', reason: 'Network' });
    expect(sinks[0]).toMatchObject({ discarded: true, committed: false });
  });

  it('refuses more than this browser can hold before it reads any file', async () => {
    // Arrange
    const { file, download, paths } = setup({ hashVerifyMax: 10 });

    // Act
    const outcome = await download([file('a.txt', 6), file('b.txt', 6)]);

    // Assert
    expect(outcome).toEqual({ kind: 'Failed', reason: 'TooLarge' });
    expect(paths).toEqual([]);
  });

  it('asks the server for nothing when the save dialog is closed', async () => {
    // Arrange
    const { folder, download, paths, service } = setup({ picker: 'cancelled' });

    // Act
    const outcome = await download([folder('Trips')]);

    // Assert
    expect(outcome).toEqual({ kind: 'Failed', reason: 'Cancelled' });
    expect(service.jobs[0]?.state).toBe('cancelled');
    expect(paths).toEqual([]);
  });

  it('stops on Cancel and throws away what was written', async () => {
    // Arrange
    const { hooks, file, download, service, sinks, content } = setup({ picker: 'chosen' });
    const items = [file('a.txt', 3), file('b.txt', 3)];
    let release: () => void = () => {};
    hooks.answer = (path) =>
      path.includes(items[1]?.node_id as string)
        ? new Promise<Response>((resolve) => {
            release = () =>
              void content.fetch(new Request(`http://localhost${path}`)).then(resolve);
          })
        : undefined;

    // Act
    const ending = download(items);
    await vi.waitFor(() => expect(service.jobs[0]?.files).toEqual({ done: 1, total: 2 }));
    service.cancelDownload(service.jobs[0]?.id as string);
    const outcome = await ending;
    release();

    // Assert
    expect(outcome).toEqual({ kind: 'Failed', reason: 'Cancelled' });
    await vi.waitFor(() => expect(sinks[0]?.discarded).toBe(true));
    expect(sinks[0]?.committed).toBe(false);
  });
});
