import { describe, expect, it, vi } from 'vitest';
import { rejectWhenAborted } from '../../../tests/support/abortable';
import { patternBytes, patternFile, sameBytes } from '../../../tests/support/files';
import { json, problem } from '../../../tests/support/http';
import { inProcessWorker, pageApi } from '../../../tests/support/inProcessWorker';
import { TransferService } from '.';
import {
  BLOCK_PUT,
  PARENT,
  SIZE,
  installResumeHooks,
  recordStored,
  settle,
  world,
} from './service.resume.test-support';

const SHARE = '0190cccc-0000-7000-8000-000000000001';
const OTHER_SHARE = '0190cccc-0000-7000-8000-000000000002';
const OWN_FOLDER = '0190aaaa-0000-7000-8000-00000000f002';
const SHARED = '/api/v1/received-shares/:id';
const SHARED_BLOCK_PUT = BLOCK_PUT.replace('/api/v1', SHARED);

installResumeHooks();

const small = (...names: string[]) => names.map((name) => new File([name], name));

describe('uploads into a folder somebody shared', () => {
  it('sends a large file through the share only, and its record names the share until it is done', async () => {
    // Arrange
    const w = world();
    let release = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    w.server.faults.push((request, route) =>
      route === SHARED_BLOCK_PUT ? gate.then(() => w.server.bypass(request)) : undefined,
    );
    const file = patternFile(SIZE, 'big.bin');
    const service = w.tab();

    // Act
    await service.enqueueUpload([file], PARENT, [], SHARE);
    await recordStored(w.records);
    const [record] = await w.records.list('account-a');
    release();
    await settle(service);

    // Assert
    expect(record).toMatchObject({ shareId: SHARE, parentId: PARENT });
    expect(service.jobs[0]?.state).toBe('done');
    expect([...w.server.trees]).toEqual([SHARE]);
    const sent = w.server.contents.get(w.server.nodes[0]?.nodeId ?? '');
    expect(sameBytes(sent, new Uint8Array(await file.arrayBuffer()))).toBe(true);
    expect(await w.records.list('account-a')).toEqual([]);
  });

  it.each(['the same file', 'a changed file', 'nothing, it is cancelled'])(
    'goes on in the share after the tab closed: %s',
    async (selected) => {
      // Arrange
      const w = world();
      const service = w.tab();
      w.server.faults.push((_request, route) =>
        route === SHARED_BLOCK_PUT ? new Promise<Response>(() => {}) : undefined,
      );
      await service.enqueueUpload([patternFile(SIZE, 'big.bin')], PARENT, [], SHARE);
      await recordStored(w.records);
      service.suspend();
      w.server.faults.length = 0;
      w.server.trees.clear();
      const later = w.tab();
      await later.loadStopped();
      const id = later.jobs[0]?.id ?? '';

      // Act
      if (selected === 'the same file') {
        await later.resumeUpload(patternFile(SIZE, 'big.bin'), id);
      } else if (selected === 'a changed file') {
        await later.resumeUpload(patternFile(SIZE + 1, 'big.bin'), id);
      } else {
        later.cancelUpload(id);
        await vi.waitFor(() => expect(w.server.deleted).toHaveLength(1));
      }
      await settle(later);

      // Assert
      expect([...w.server.trees]).toEqual([SHARE]);
      expect(w.server.nodes).toHaveLength(selected.startsWith('nothing') ? 0 : 1);
      expect(w.server.deleted).toHaveLength(selected === 'the same file' ? 0 : 1);
    },
  );

  describe('two stopped uploads of one name, one to the own files and one to a shared folder', () => {
    const own = patternFile(SIZE, 'IMG_0001.MOV');
    const shared = patternFile(SIZE + 1, 'IMG_0001.MOV');

    /** Both stopped with their tabs; the shared one is the older. */
    async function bothStopped() {
      const w = world();
      w.server.faults.push((_request, route) =>
        route.includes('/blocks/') ? new Promise<Response>(() => {}) : undefined,
      );
      for (const [at, file, parentId, shareId] of [
        [1, shared, PARENT, SHARE],
        [2, own, OWN_FOLDER, null],
      ] as const) {
        const tab = w.tab();
        await tab.enqueueUpload([file], parentId, [], shareId);
        await vi.waitFor(async () => expect(await w.records.list('account-a')).toHaveLength(at), {
          timeout: 15_000,
        });
        tab.suspend();
      }
      w.server.faults.length = 0;
      const later = w.tab();
      await later.loadStopped();
      return { w, later };
    }

    it('continues each with its own file, in whatever order they are picked', async () => {
      // Arrange
      const { w, later } = await bothStopped();

      // Act
      const left = later.resumeSame([own, shared]);
      await vi.waitFor(() => expect(w.server.nodes).toHaveLength(2), { timeout: 15_000 });
      await settle(later);

      // Assert
      expect(left).toEqual({ changed: [], unknown: [] });
      expect(later.jobs.map((job) => [job.shareId, job.state])).toEqual([
        [SHARE, 'done'],
        [null, 'done'],
      ]);
      expect(w.server.nodes.map((node) => [node.parentId, node.size]).sort()).toEqual(
        [
          [PARENT, SIZE + 1],
          [OWN_FOLDER, SIZE],
        ].sort(),
      );
    });

    it('sends nothing for a file of that name that is neither of them', async () => {
      // Arrange
      const { w, later } = await bothStopped();
      const before = w.server.requests.length;

      // Act
      const left = later.resumeSame([
        patternFile(SIZE + 2, 'IMG_0001.MOV'),
        new File([patternBytes(SIZE)], 'IMG_0001.MOV', { lastModified: 1_800_000_000_000 }),
        patternFile(SIZE, 'other.mov'),
      ]);
      await new Promise((resolve) => setTimeout(resolve, 50));

      // Assert
      expect(left).toEqual({ changed: ['IMG_0001.MOV', 'IMG_0001.MOV'], unknown: ['other.mov'] });
      expect(later.jobs.map((job) => job.state)).toEqual(['stopped', 'stopped']);
      expect(w.server.requests).toHaveLength(before);
      expect(await w.records.list('account-a')).toHaveLength(2);
    });
  });

  it('ends the session in the share when a running upload is cancelled', async () => {
    // Arrange
    const w = world();
    w.server.faults.push((request, route) =>
      route === SHARED_BLOCK_PUT
        ? new Promise<Response>((_resolve, reject) => rejectWhenAborted(request, reject))
        : undefined,
    );
    const service = w.tab();
    await service.enqueueUpload([patternFile(SIZE, 'big.bin')], PARENT, [], SHARE);
    await recordStored(w.records);

    // Act
    service.cancelUpload(service.jobs[0]?.id ?? '');
    await settle(service);

    // Assert
    await vi.waitFor(() => expect(w.server.deleted).toHaveLength(1));
    expect([...w.server.trees]).toEqual([SHARE]);
  });

  it('commits small files of different trees apart, each to its own tree', async () => {
    // Arrange
    const w = world();
    const committed: [string | undefined, string[]][] = [];
    w.server.faults.push((request, route) => {
      if (!route.endsWith('/commits:batch')) return undefined;
      const share = /received-shares\/([^/]+)/.exec(request.url)?.[1];
      return request
        .clone()
        .json()
        .then((body: { entries: { name: string }[] }) => {
          committed.push([share, body.entries.map((entry) => entry.name)]);
          return w.server.bypass(request);
        });
    });
    const service = w.tab();

    // Act
    await Promise.all([
      service.enqueueUpload(small('own-1.txt', 'own-2.txt'), OWN_FOLDER),
      service.enqueueUpload(small('kim-1.txt', 'kim-2.txt'), PARENT, [], SHARE),
      service.enqueueUpload(small('ada-1.txt'), PARENT, [], OTHER_SHARE),
    ]);
    await settle(service);

    // Assert
    expect(service.jobs.map((job) => job.state)).toEqual(['done', 'done', 'done']);
    const treeOfName: Record<string, string | undefined> = {
      own: undefined,
      kim: SHARE,
      ada: OTHER_SHARE,
    };
    for (const [share, names] of committed)
      expect(names.map((name) => treeOfName[name.slice(0, 3)])).toEqual(names.map(() => share));
    expect(committed.flatMap(([, names]) => names).sort()).toEqual(
      ['ada-1.txt', 'kim-1.txt', 'kim-2.txt', 'own-1.txt', 'own-2.txt'].sort(),
    );
  });

  it('makes the folders of a folder upload in the share', async () => {
    // Arrange
    const w = world();
    const made: string[] = [];
    w.server.faults.push((request, route) => {
      if (route !== `POST ${SHARED}/nodes`) return undefined;
      return request.json().then((body: { name: string }) => {
        made.push(body.name);
        return json({ node_id: OWN_FOLDER, name: body.name, kind: 'folder', state: 'live' }, 201);
      });
    });
    const service = w.tab();

    // Act
    const file = new File(['n'], 'n.txt');
    await service.enqueueUpload([{ file, relativePath: 'Trip/n.txt' }], PARENT, [], SHARE);
    await settle(service);

    // Assert
    expect(made).toEqual(['Trip']);
    expect(w.server.nodes.map((node) => [node.name, node.parentId])).toEqual([
      ['n.txt', OWN_FOLDER],
    ]);
    expect([...w.server.trees]).toEqual([SHARE]);
  });

  it.each([
    {
      status: 404,
      code: 'not_found',
      error: 'NoAccess',
      text: 'You can no longer change files here.',
    },
    {
      status: 403,
      code: 'forbidden',
      error: 'NoAccess',
      text: 'You can no longer change files here.',
    },
    {
      status: 507,
      code: 'quota_exceeded',
      error: 'QuotaExceeded',
      text: 'The storage of the folder’s owner is full.',
    },
  ])('stops the whole selection at $code and says why', async ({ status, code, error, text }) => {
    // Arrange
    const w = world();
    w.server.faults.push((_request, route) =>
      route.startsWith(`PUT ${SHARED}/staged-uploads`) ? problem(status, code) : undefined,
    );
    const service = w.tab();

    // Act
    await service.enqueueUpload(small('a.txt', 'b.txt', 'c.txt'), PARENT, [], SHARE);
    await settle(service);

    // Assert
    expect(service.jobs).toHaveLength(1);
    expect(service.jobs[0]).toMatchObject({ state: 'failed', error, errorText: text });
  });

  it.each([
    { shareId: null, told: true },
    { shareId: SHARE, told: false },
  ])(
    'tells the app of a full storage only when it is the own one ($told)',
    async ({ shareId, told }) => {
      // Arrange
      const w = world();
      const heard: string[] = [];
      const api = pageApi(w.server);
      api.setErrorHandler((error) => heard.push(error.code));
      const { connect } = inProcessWorker(w.server);
      const service = new TransferService({ api, connect, batchRetryMs: 0 });
      w.server.faults.push((_request, route) =>
        /staged-uploads|commits:batch/.test(route) ? problem(507, 'quota_exceeded') : undefined,
      );

      // Act
      await service.enqueueUpload(small('a.txt'), PARENT, [], shareId);
      await settle(service);
      await service.saveFile(new Blob(['x']), {
        shareId,
        parentId: PARENT,
        name: 'a.txt',
        baseRevision: 'r1',
      });

      // Assert
      expect(new Set(heard)).toEqual(new Set(told ? ['quota_exceeded'] : []));
    },
  );

  it('saves an edited file through the share, and says so when the access is gone', async () => {
    // Arrange
    const w = world();
    const service = w.tab();
    const target = { shareId: SHARE, parentId: PARENT, name: 'a.txt', baseRevision: 'r1' };

    // Act
    const saved = await service.saveFile(new Blob(['x']), target);
    w.server.faults.push((_request, route) =>
      route === `POST ${SHARED}/commits:batch` ? problem(404, 'not_found') : undefined,
    );
    const refused = await service.saveFile(new Blob(['y']), target);

    // Assert
    expect(saved.ok).toBe(true);
    expect([...w.server.trees]).toEqual([SHARE]);
    expect(refused).toEqual({
      ok: false,
      error: { code: 'NoAccess', text: 'You can no longer change files here.' },
    });
  });
});
