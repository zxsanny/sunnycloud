import { describe, expect, it, vi } from 'vitest';
import { json, problem } from '../../../tests/support/http';
import { inProcessWorker, pageApi } from '../../../tests/support/inProcessWorker';
import { UploadServer, type ServerOptions } from '../../../tests/support/uploadServer';
import { MAX_INFLIGHT_FILES, TransferService, type JobProgress, type UploadSource } from '.';

const PARENT = '0190aaaa-0000-7000-8000-00000000f001';
const STAGE = 'PUT /api/v1/staged-uploads/:id';
const BATCH = 'POST /api/v1/commits:batch';

function setup(options: ServerOptions = {}) {
  const server = new UploadServer(options);
  const worker = inProcessWorker(server);
  const service = new TransferService({
    api: pageApi(server),
    connect: worker.connect,
    batchRetryMs: 0,
  });
  return { server, service };
}

const tiny = (count: number) =>
  Array.from({ length: count }, (_, i) => new File([new Uint8Array((i % 9) + 1)], `file-${i}.bin`));

const ended = (jobs: JobProgress[]) =>
  jobs.every((j) => j.state === 'done' || j.state === 'failed' || j.state === 'cancelled');

async function settle(service: TransferService) {
  await vi.waitFor(() => expect(ended(service.jobs)).toBe(true), { timeout: 20_000 });
}

const count = (server: UploadServer, route: string) =>
  server.requests.filter((r) => r === route).length;

/** Every batch request waits until `release()`; later ones pass at once. */
function holdBatches(server: UploadServer) {
  let open: () => void = () => {};
  const gate = new Promise<void>((resolve) => (open = resolve));
  server.faults.push((request, route) =>
    route === BATCH ? gate.then(() => server.bypass(request)) : undefined,
  );
  return { release: () => open() };
}

/** The folder routes of the server: `POST /nodes` makes a folder; the order of the calls is kept. */
function folderRoutes(server: UploadServer) {
  const made: { parentId: string; name: string; nodeId: string }[] = [];
  server.faults.push((request, route) => {
    if (route !== 'POST /api/v1/nodes') return undefined;
    return request.json().then((body: { parent_id: string; name: string }) => {
      const nodeId = `0190bbbb-0000-7000-8000-${String(made.length + 1).padStart(12, '0')}`;
      made.push({ parentId: body.parent_id, name: body.name, nodeId });
      return json(
        {
          node_id: nodeId,
          parent_id: body.parent_id,
          name: body.name,
          kind: 'folder',
          state: 'live',
        },
        201,
      );
    });
  });
  return made;
}

describe('the in-flight cap (AC-5, PT-16-4 unit half)', () => {
  it('reads no more than 200 files of a selection while nothing can be committed, then uploads every one', async () => {
    // Arrange
    const { server, service } = setup({ batchMaxEntries: 100 });
    const files = tiny(1000);
    const read = new Set<number>();
    const selection = new Proxy(files, {
      get(target, key, receiver) {
        if (typeof key === 'string' && /^\d+$/.test(key)) read.add(Number(key));
        return Reflect.get(target, key, receiver) as unknown;
      },
    });
    const gate = holdBatches(server);

    // Act
    await service.enqueueUpload(selection, PARENT);
    // The first batch is held: its 100 files and the next 100 staged files fill the cap.
    await vi.waitFor(() => expect(count(server, STAGE)).toBe(MAX_INFLIGHT_FILES), {
      timeout: 15_000,
    });
    const readWhileHeld = read.size;
    const batchesWhileHeld = count(server, BATCH);
    gate.release();
    await settle(service);

    // Assert
    expect(readWhileHeld).toBe(MAX_INFLIGHT_FILES);
    expect(batchesWhileHeld).toBe(1);
    expect(server.nodes).toHaveLength(1000);
    expect(Math.max(...server.batches.map((b) => b.entries))).toBeLessThanOrEqual(100);
    expect(service.jobs.map((j) => [j.state, j.files])).toEqual([
      ['done', { done: 1000, total: 1000 }],
    ]);
  });

  it('commits what is staged when the cap is reached below batch_max_entries, so the queue never stalls', async () => {
    // Arrange: a batch may hold 500 entries, but only 200 files are ever in flight.
    const { server, service } = setup({ batchMaxEntries: 500 });

    // Act
    await service.enqueueUpload(tiny(450), PARENT);
    await settle(service);

    // Assert
    expect(server.nodes).toHaveLength(450);
    expect(Math.max(...server.batches.map((b) => b.entries))).toBeLessThanOrEqual(
      MAX_INFLIGHT_FILES,
    );
  });
});

describe('cancelling a selection (AC-7)', () => {
  it('sends nothing further after a cancel during a running batch, and keeps the files committed before', async () => {
    // Arrange
    const { server, service } = setup({ batchMaxEntries: 100 });
    const gate = holdBatches(server);
    const result = await service.enqueueUpload(tiny(300), PARENT);
    if (!result.ok) throw new Error('enqueue failed');
    await vi.waitFor(() => expect(count(server, STAGE)).toBe(MAX_INFLIGHT_FILES), {
      timeout: 15_000,
    });

    // Act
    service.cancelUpload(result.value[0] ?? '');
    const stagedAtCancel = count(server, STAGE);
    gate.release();
    // The row says cancelled at once; the batch already on the wire still ends with its answer.
    await vi.waitFor(() => expect(service.jobs[0]?.files?.done).toBe(100));

    // Assert
    expect(count(server, STAGE)).toBe(stagedAtCancel);
    expect(count(server, BATCH)).toBe(1);
    expect(server.nodes).toHaveLength(100);
    expect(service.jobs.map((j) => [j.state, j.files])).toEqual([
      ['cancelled', { done: 100, total: 300 }],
    ]);
  });

  it('sends no request for a selection cancelled while it waits behind another', async () => {
    // Arrange
    const { server, service } = setup({ batchMaxEntries: 100 });
    const gate = holdBatches(server);
    await service.enqueueUpload(tiny(300), PARENT);
    const second = await service.enqueueUpload(
      [new File(['1'], 'later-1'), new File(['2'], 'later-2')],
      PARENT,
    );
    if (!second.ok) throw new Error('enqueue failed');

    // Act
    service.cancelUpload(second.value[0] ?? '');
    gate.release();
    await settle(service);

    // Assert
    expect(server.nodes.map((n) => n.name).filter((n) => n.startsWith('later'))).toEqual([]);
    expect(count(server, STAGE)).toBe(300);
    expect(service.jobs[1]?.state).toBe('cancelled');
  });
});

describe('folder uploads (AC-6)', () => {
  const source = (relativePath: string): UploadSource => ({
    file: new File([relativePath], relativePath.split('/').pop() ?? relativePath),
    relativePath,
  });

  it('creates each folder once, parents first, and commits every file into its folder', async () => {
    // Arrange
    const { server, service } = setup();
    const made = folderRoutes(server);
    const sources = [
      source('Trip/a.txt'),
      source('Trip/day-1/b.txt'),
      source('Trip/day-1/night/c.txt'),
      source('Trip/d.txt'),
    ];

    // Act
    await service.enqueueUpload(sources, PARENT);
    await settle(service);

    // Assert
    const id = (name: string) => made.find((f) => f.name === name)?.nodeId;
    expect(made.map((f) => [f.name, f.parentId])).toEqual([
      ['Trip', PARENT],
      ['day-1', id('Trip')],
      ['night', id('day-1')],
    ]);
    const parentOf = (name: string) => server.nodes.find((n) => n.name === name)?.parentId;
    expect([parentOf('a.txt'), parentOf('b.txt'), parentOf('c.txt'), parentOf('d.txt')]).toEqual([
      id('Trip'),
      id('day-1'),
      id('night'),
      id('Trip'),
    ]);
    expect(service.jobs.map((j) => [j.name, j.state])).toEqual([['Trip · 4 files', 'done']]);
  });

  it('adds to a folder of the same name that is already there', async () => {
    // Arrange
    const { server, service } = setup();
    const existing = '0190cccc-0000-7000-8000-000000000001';
    server.faults.push((_request, route) => {
      if (route === 'POST /api/v1/nodes') return problem(409, 'name_conflict');
      if (route === 'GET /api/v1/nodes/:id/children') {
        return json({
          items: [{ node_id: existing, name: 'Trip', kind: 'folder', state: 'live' }],
          next: null,
        });
      }
      return undefined;
    });

    // Act
    await service.enqueueUpload([source('Trip/a.txt')], PARENT);
    await settle(service);

    // Assert
    expect(server.nodes.map((n) => [n.name, n.parentId])).toEqual([['a.txt', existing]]);
  });

  it('fails the selection with its message and sends no file when its folder cannot be created', async () => {
    // Arrange
    const { server, service } = setup();
    server.faults.push((_request, route) =>
      route === 'POST /api/v1/nodes' ? problem(404, 'parent_not_found') : undefined,
    );

    // Act
    await service.enqueueUpload([source('Trip/a.txt'), source('Trip/b.txt')], PARENT);
    await settle(service);

    // Assert
    expect(service.jobs.map((j) => [j.state, j.error, j.errorText])).toEqual([
      [
        'failed',
        'ParentNotFound',
        'The folder "Trip" could not be created: The folder no longer exists.',
      ],
    ]);
    expect(count(server, STAGE)).toBe(0);
  });

  it('fails the selection and takes the next one when creating its folder throws', async () => {
    // Arrange
    const { server, service } = setup();
    const logged = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    server.faults.push((_request, route) =>
      route === 'POST /api/v1/nodes'
        ? Promise.reject(new Error('an answer the client throws on'))
        : undefined,
    );
    await service.enqueueUpload([source('Trip/a.txt')], PARENT);

    // Act
    await service.enqueueUpload([new File(['x'], 'next.bin')], PARENT);
    await vi.waitFor(() => expect(ended(service.jobs)).toBe(true), { timeout: 5_000 });

    // Assert
    expect(service.jobs.map((j) => [j.state, j.error, j.errorText])).toEqual([
      ['failed', 'Failed', 'The folder "Trip" could not be created: The upload failed.'],
      ['done', undefined, undefined],
    ]);
    expect(logged).toHaveBeenCalledOnce();
    logged.mockRestore();
  });

  it('creates a dropped empty folder although no file goes into it', async () => {
    // Arrange
    const { server, service } = setup();
    const made = folderRoutes(server);

    // Act
    await service.enqueueUpload([], PARENT, ['Empty', 'Trip/nothing']);
    await settle(service);

    // Assert
    expect(made.map((f) => f.name)).toEqual(['Empty', 'Trip', 'nothing']);
    expect(service.jobs.map((j) => [j.name, j.state])).toEqual([['Empty · 0 files', 'done']]);
  });
});
