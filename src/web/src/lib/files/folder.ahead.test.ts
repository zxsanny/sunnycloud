import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer, type Node } from '../../../tests/support/treeServer';
import { folderStore } from './index';

// The folders of the photo grid (loop 40): all of them stand above the files from the start, also those that sort
// after the loaded page of 200 rows.
let server: TreeServer;
let zebra: Node;
let yak: Node;

const names = () => folderStore.gridItems.map((node) => node.name);
const folders = () =>
  folderStore.gridItems.filter((node) => node.kind === 'folder').map((node) => node.name);
const asked = () => server.requests.filter((r) => r.query.get('kind') === 'folder').length;

beforeEach(() => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  server.add(server.root, { name: 'alpha', kind: 'folder' });
  for (let i = 0; i < 450; i += 1)
    server.add(server.root, { name: `f-${String(i).padStart(3, '0')}`, kind: 'file' });
  yak = server.add(server.root, { name: 'yak', kind: 'folder' });
  zebra = server.add(server.root, { name: 'zebra', kind: 'folder' });
});
afterEach(() => vi.unstubAllGlobals());

async function openGrid() {
  await folderStore.open(null);
  await folderStore.loadFolders();
}

describe('the folders after the loaded page', () => {
  it('are all there before any other page is loaded, and each stays once when its page comes', async () => {
    // Act
    await openGrid();
    const first = folders();
    const listed = folderStore.items.length;
    while (folderStore.next !== null) await folderStore.loadMore();

    // Assert
    expect(first).toEqual(['alpha', 'yak', 'zebra']);
    expect(listed).toBe(200);
    expect(folders()).toEqual(['alpha', 'yak', 'zebra']);
    expect(names()).toHaveLength(453);
    expect(folderStore.items).toHaveLength(453);
    expect(asked()).toBe(1);
  });

  it('are not asked for when the first page holds the whole folder', async () => {
    // Arrange
    const small = server.add(server.root, { name: 'small', kind: 'folder' });
    server.add(small, { name: 'inner', kind: 'folder' });

    // Act
    await folderStore.open(small.node_id);
    await folderStore.loadFolders();

    // Assert
    expect(folderStore.foldersReady).toBe(true);
    expect(folders()).toEqual(['inner']);
    expect(asked()).toBe(0);
  });

  it('follow what other devices do: new, renamed, deleted, moved', async () => {
    // Arrange
    await openGrid();
    const parent = server.root.node_id;

    // Act
    folderStore.upsert({ ...zebra, node_id: 'new', name: 'walrus', seq: 900 });
    folderStore.upsert({ ...zebra, name: 'beta', seq: 901 });
    folderStore.remove(yak.node_id, 902);
    const after = folders();
    folderStore.upsert({ ...yak, parent_id: parent, seq: 1 });
    folderStore.upsert({ ...zebra, node_id: 'new', parent_id: 'elsewhere', seq: 903 });

    // Assert
    expect(after).toEqual(['alpha', 'beta', 'walrus']);
    expect(folders()).toEqual(['alpha', 'beta']);
    expect(folderStore.items.map((node) => node.name).slice(0, 3)).toEqual([
      'alpha',
      'beta',
      'f-000',
    ]);
  });

  it('keeps a newer name when the page with the older one arrives', async () => {
    // Arrange
    await openGrid();
    folderStore.upsert({ ...yak, name: 'zz-last', seq: 900 });

    // Act
    while (folderStore.next !== null) await folderStore.loadMore();

    // Assert
    expect(folders()).toEqual(['alpha', 'zebra', 'zz-last']);
    expect(names()).toHaveLength(453);
  });

  it('reads them again after a reload, and keeps the old ones on the page until then', async () => {
    // Arrange
    await openGrid();
    server.add(server.root, { name: 'xerus', kind: 'folder' });

    // Act
    await folderStore.reload();
    const between = folders();
    const missing = folderStore.foldersMissing;
    await folderStore.loadFolders();

    // Assert
    expect(between).toEqual(['alpha', 'yak', 'zebra']);
    expect(missing).toBe(true);
    expect(folders()).toEqual(['alpha', 'xerus', 'yak', 'zebra']);
    expect(folderStore.foldersMissing).toBe(false);
  });

  it('drops an answer for a folder that is no longer open, and reads the folders of the open one', async () => {
    // Arrange
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => (release = resolve));
    const other = server.add(server.root, { name: 'other', kind: 'folder' });
    for (let i = 0; i < 201; i += 1) server.add(other, { name: `g-${i}`, kind: 'file' });
    server.add(other, { name: 'last', kind: 'folder' });
    await folderStore.open(null);
    let hold = true;
    server.intercept = () => {
      const request = server.requests.at(-1);
      if (!hold || request?.query.get('kind') !== 'folder') return undefined;
      hold = false;
      return gate.then(() => Response.json({ items: [zebra], next: null }));
    };
    const late = folderStore.loadFolders();
    await folderStore.open(other.node_id);

    // Act
    const now = folderStore.loadFolders();
    release();
    await Promise.all([late, now]);

    // Assert
    expect(folders()).toEqual(['last']);
    expect(folderStore.foldersMissing).toBe(false);
  });

  it('come with their pages when they cannot be read', async () => {
    // Arrange
    server.intercept = () =>
      server.requests.at(-1)?.query.get('kind') === 'folder'
        ? Response.json({ code: 'internal', status: 500 }, { status: 500 })
        : undefined;

    // Act
    await openGrid();
    const ready = folderStore.foldersReady;
    const first = folders();
    while (folderStore.next !== null) await folderStore.loadMore();

    // Assert
    expect(ready).toBe(true);
    expect(first).toEqual(['alpha']);
    expect(folders()).toEqual(['alpha', 'yak', 'zebra']);
  });
});
