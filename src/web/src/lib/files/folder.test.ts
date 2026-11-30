import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json } from '../../../tests/support/http';
import { TreeServer, makeNode } from '../../../tests/support/treeServer';
import { folderStore } from './folder.svelte';

let server: TreeServer;

beforeEach(async () => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  server.add(server.root, { name: 'b-folder', kind: 'folder' });
  server.add(server.root, { name: 'b.txt', kind: 'file' });
  server.add(server.root, { name: 'd.txt', kind: 'file' });
  await folderStore.open(null);
});
afterEach(() => vi.unstubAllGlobals());

const names = () => folderStore.items.map((i) => i.name);
const row = (name: string, extra: object = {}) =>
  makeNode({ name, kind: 'file', parent_id: server.root.node_id, seq: 5, ...extra });

describe('the folder store: first load and paging', () => {
  it("opens the root, lists in the server's order and reads the ancestors by id", async () => {
    // Assert
    expect(folderStore.status).toBe('ready');
    expect(names()).toEqual(['b-folder', 'b.txt', 'd.txt']);
    await vi.waitFor(() =>
      expect(folderStore.trail.map((n) => n.node_id)).toEqual([server.root.node_id]),
    );
  });

  it('walks up the parents for the trail of a nested folder', async () => {
    // Arrange
    const inner = server.add(
      server.nodes.get(
        [...server.nodes.values()].find((n) => n.name === 'b-folder')?.node_id ?? '',
      )!,
      {
        name: 'inner',
        kind: 'folder',
      },
    );

    // Act
    await folderStore.open(inner.node_id);

    // Assert
    await vi.waitFor(() =>
      expect(folderStore.trail.map((n) => n.name)).toEqual(['', 'b-folder', 'inner']),
    );
  });
});

describe('the folder store: merging rows by node id and feed position', () => {
  it('inserts a new row at its sorted place', () => {
    // Act
    folderStore.upsert(row('c.txt'));

    // Assert
    expect(names()).toEqual(['b-folder', 'b.txt', 'c.txt', 'd.txt']);
  });

  it('replaces a row of the same node when the feed position is not older', () => {
    // Arrange
    const held = folderStore.items.find((i) => i.name === 'b.txt');

    // Act
    folderStore.upsert({
      ...(held as NonNullable<typeof held>),
      size: 999,
      seq: (held?.seq ?? 0) + 1,
    });

    // Assert
    expect(folderStore.items.find((i) => i.name === 'b.txt')?.size).toBe(999);
    expect(names()).toHaveLength(3);
  });

  it('ignores a stale row with a lower feed position', () => {
    // Arrange
    const held = folderStore.items.find((i) => i.name === 'b.txt');
    folderStore.upsert({ ...(held as NonNullable<typeof held>), seq: 10, size: 1 });

    // Act
    folderStore.upsert({ ...(held as NonNullable<typeof held>), seq: 9, size: 2 });

    // Assert
    expect(folderStore.items.find((i) => i.name === 'b.txt')?.size).toBe(1);
  });

  it('removes a row on a tombstone', () => {
    // Arrange
    const held = folderStore.items.find((i) => i.name === 'b.txt');

    // Act
    folderStore.upsert({ ...(held as NonNullable<typeof held>), state: 'tombstone', seq: 99 });

    // Assert
    expect(names()).toEqual(['b-folder', 'd.txt']);
  });

  it('ignores a row of another folder', () => {
    // Act
    folderStore.upsert(
      makeNode({ name: 'elsewhere', kind: 'file', parent_id: 'some-other-folder' }),
    );

    // Assert
    expect(names()).toHaveLength(3);
  });

  it('leaves a new row that sorts after the last loaded one to paging while more pages follow', () => {
    // Arrange
    folderStore.next = 'c:3';

    // Act
    folderStore.upsert(row('zzz.txt'));

    // Assert
    expect(names()).not.toContain('zzz.txt');
  });

  it('moves a row a newer Change renamed to its new sorted place', () => {
    // Arrange
    const held = folderStore.items.find((i) => i.name === 'b.txt');

    // Act
    folderStore.upsert({ ...(held as NonNullable<typeof held>), name: 'e.txt', seq: 7 });

    // Assert
    expect(names()).toEqual(['b-folder', 'd.txt', 'e.txt']);
  });

  it('records a pushed thumbnail state for a content hash', () => {
    // Act
    folderStore.setThumbState('h1', 'ready');

    // Assert
    expect(folderStore.thumbs.h1).toBe('ready');
  });
});

describe("the folder store: the server's order (name key alone, code points)", () => {
  const folder = (name: string) => row(name, { kind: 'folder' });

  it('shows a new file that sorts before the last loaded row when that row is a folder', async () => {
    // Arrange
    server.add(server.root, { name: 'e-folder', kind: 'folder' });
    await folderStore.open(null);
    folderStore.next = 'c:4';

    // Act
    folderStore.upsert(row('c.txt'));

    // Assert
    expect(names()).toEqual(['b-folder', 'b.txt', 'c.txt', 'd.txt', 'e-folder']);
  });

  it('leaves a new folder that sorts after the last loaded file to paging', () => {
    // Arrange
    folderStore.next = 'c:3';

    // Act
    folderStore.upsert(folder('zz-folder'));

    // Assert
    expect(names()).not.toContain('zz-folder');
  });

  it('inserts files and folders, case and NFD variants, where the server lists them', () => {
    // Arrange
    const arriving = [
      folder('Zeta'),
      row('alpha.txt'),
      folder('C-folder'),
      row('strata.txt'),
      row('Straße.txt'),
      row('e\u0301z.txt'),
      row('\u00e9.txt'),
      folder('echo'),
    ];

    // Act
    for (const node of arriving) folderStore.upsert(node);

    // Assert
    expect(names()).toEqual([
      'alpha.txt',
      'b-folder',
      'b.txt',
      'C-folder',
      'd.txt',
      'echo',
      'Straße.txt',
      'strata.txt',
      'Zeta',
      '\u00e9.txt',
      'e\u0301z.txt',
    ]);
  });
});

describe('the folder store: a PATCH answer against a newer pushed Change', () => {
  it('keeps the held row when a Change with a higher seq landed before the answer', async () => {
    // Arrange
    const held = folderStore.items.find((i) => i.name === 'b.txt') as NonNullable<
      ReturnType<typeof folderStore.items.find>
    >;
    let answer: () => void = () => undefined;
    const answered = new Promise<void>((resolve) => (answer = resolve));
    server.intercept = (method) =>
      method === 'PATCH'
        ? answered.then(() => json({ ...held, name: 'renamed.txt', seq: held.seq + 1 }))
        : undefined;
    const renaming = folderStore.renameNode(held, 'renamed.txt');
    folderStore.upsert({ ...held, name: 'newer.txt', seq: held.seq + 2 });

    // Act
    answer();
    const result = await renaming;

    // Assert
    expect(result.ok).toBe(true);
    expect(names()).toEqual(['b-folder', 'd.txt', 'newer.txt']);
  });

  it('applies the answer when it is the newer state', async () => {
    // Arrange
    const held = folderStore.items.find((i) => i.name === 'b.txt') as NonNullable<
      ReturnType<typeof folderStore.items.find>
    >;
    server.intercept = (method) =>
      method === 'PATCH' ? json({ ...held, name: 'e.txt', seq: held.seq + 1 }) : undefined;

    // Act
    await folderStore.renameNode(held, 'e.txt');

    // Assert
    expect(names()).toEqual(['b-folder', 'd.txt', 'e.txt']);
  });
});
