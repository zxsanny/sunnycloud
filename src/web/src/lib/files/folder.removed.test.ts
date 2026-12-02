import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json } from '../../../tests/support/http';
import { TreeServer, makeNode } from '../../../tests/support/treeServer';
import { folderStore, removalMemorySizeForTests } from './folder.svelte';

// AZ-4418: the store remembers the feed position at which a row left the open folder, so an older answer or frame for
// that node does not bring the row back; the memory stays bounded (only rows it held, or while a request is in flight).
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
const heldRow = (name: string) =>
  folderStore.items.find((i) => i.name === name) as NonNullable<
    ReturnType<typeof folderStore.items.find>
  >;
const remembered = removalMemorySizeForTests;
const elsewhere = '0190dddd-0000-7000-8000-0000000000ff';

/** Holds back the answer of one method's requests until the returned `release` is called. */
function holdBack(method: string, answer: () => Response) {
  let release: () => void = () => undefined;
  const released = new Promise<void>((resolve) => (release = resolve));
  server.intercept = (m) => (m === method ? released.then(answer) : undefined);
  return () => release();
}

describe('the folder store: a row it removed while the folder is open', () => {
  it('does not list a node a Change moved away (seq 9) again for an older PATCH answer (seq 8)', async () => {
    // Arrange
    const held = heldRow('b.txt');
    const release = holdBack('PATCH', () => json({ ...held, name: 'renamed.txt', seq: 8 }));
    const renaming = folderStore.renameNode(held, 'renamed.txt');
    folderStore.remove(held.node_id, 9);

    // Act
    release();
    const result = await renaming;

    // Assert
    expect(result.ok).toBe(true);
    expect(names()).toEqual(['b-folder', 'd.txt']);
  });

  it('lists the node again when a later Change (seq 10) brings it back', () => {
    // Arrange
    const held = heldRow('b.txt');
    folderStore.remove(held.node_id, 9);
    folderStore.upsert({ ...held, name: 'renamed.txt', seq: 8 });

    // Act
    folderStore.upsert({ ...held, name: 'back.txt', seq: 10 });

    // Assert
    expect(names()).toEqual(['b-folder', 'back.txt', 'd.txt']);
  });

  it('removes the row for a frame whose parent is another folder, and ignores an older frame after it', () => {
    // Arrange
    const held = heldRow('b.txt');

    // Act
    folderStore.upsert({ ...held, parent_id: elsewhere, seq: 9 });
    folderStore.upsert({ ...held, seq: 8 });

    // Assert
    expect(names()).toEqual(['b-folder', 'd.txt']);
  });

  it('ignores an older frame for a node a tombstone removed', () => {
    // Arrange
    const held = heldRow('b.txt');
    folderStore.upsert({ ...held, state: 'tombstone', seq: 9 });

    // Act
    folderStore.upsert({ ...held, name: 'c.txt', seq: 8 });

    // Assert
    expect(names()).toEqual(['b-folder', 'd.txt']);
  });

  it('keeps a held row when the removal is older than it', () => {
    // Arrange
    const held = heldRow('b.txt');
    folderStore.upsert({ ...held, seq: 10 });

    // Act
    folderStore.remove(held.node_id, 9);

    // Assert
    expect(names()).toEqual(['b-folder', 'b.txt', 'd.txt']);
  });

  it('drops a page row of a node removed at a newer feed position', async () => {
    // Arrange
    const held = heldRow('d.txt');
    folderStore.remove(held.node_id, 9);
    folderStore.next = 'c:2';

    // Act
    await folderStore.loadMore();

    // Assert
    expect(names()).toEqual(['b-folder', 'b.txt']);
  });

  it('forgets the removals when the folder is opened again', async () => {
    // Arrange
    const held = heldRow('b.txt');
    folderStore.remove(held.node_id, 9);
    await folderStore.open(null);
    folderStore.remove(held.node_id, 2);

    // Act
    folderStore.upsert({ ...held, size: 7, seq: 3 });

    // Assert
    expect(folderStore.items.find((i) => i.node_id === held.node_id)?.size).toBe(7);
  });

  it('keeps the removals over a reload: the reloaded listing and an older frame do not bring the row back', async () => {
    // Arrange
    const held = heldRow('b.txt');
    folderStore.remove(held.node_id, 9);
    await folderStore.reload();

    // Act
    folderStore.upsert({ ...held, size: 7, seq: 3 });

    // Assert
    expect(names()).toEqual(['b-folder', 'd.txt']);
  });

  it('does not list a node a Change moved away during a reload for an older PATCH answer after the reload', async () => {
    // Arrange
    const held = heldRow('b.txt');
    const release = holdBack('PATCH', () => json({ ...held, name: 'renamed.txt', seq: 8 }));
    const renaming = folderStore.renameNode(held, 'renamed.txt');
    const reloading = folderStore.reload();
    folderStore.remove(held.node_id, 9);
    await reloading;

    // Act
    release();
    await renaming;

    // Assert
    expect(names()).toEqual(['b-folder', 'd.txt']);
  });
});

describe('the folder store: the removal memory stays bounded', () => {
  it('does not remember removals of rows it never held while nothing is in flight', () => {
    // Act
    for (let i = 0; i < 10_000; i += 1) folderStore.remove(`unheld-${i}`, 100 + i);

    // Assert
    expect(remembered()).toBe(0);
  });

  it('drops a page row of a node it did not hold that left while the page was on its way, then forgets it', async () => {
    // Arrange
    const late = server.add(server.root, { name: 'e.txt', kind: 'file' });
    folderStore.next = 'c:2';
    const release = holdBack('GET', () => json({ items: [heldRow('d.txt'), late], next: null }));
    const paging = folderStore.loadMore();
    folderStore.remove(late.node_id, 9);

    // Act
    release();
    await paging;

    // Assert
    expect(names()).toEqual(['b-folder', 'b.txt', 'd.txt']);
    expect(remembered()).toBe(0);
  });

  it('ignores an older PATCH answer for a node it did not hold that left meanwhile, then forgets it', async () => {
    // Arrange
    const away = makeNode({ name: 'c.txt', kind: 'file', parent_id: elsewhere, seq: 5 });
    const release = holdBack('PATCH', () =>
      json({ ...away, parent_id: server.root.node_id, seq: 8 }),
    );
    const moving = folderStore.moveNode(away, server.root.node_id);
    folderStore.remove(away.node_id, 9);

    // Act
    release();
    await moving;

    // Assert
    expect(names()).toEqual(['b-folder', 'b.txt', 'd.txt']);
    expect(remembered()).toBe(0);
  });

  it('caps the memory at 5,000 entries while a request is in flight', async () => {
    // Arrange
    folderStore.next = 'c:2';
    const release = holdBack('GET', () => json({ items: [], next: null }));
    const paging = folderStore.loadMore();

    // Act
    for (let i = 0; i < 6_000; i += 1) folderStore.remove(`unheld-${i}`, 100 + i);
    const during = remembered();
    release();
    await paging;

    // Assert
    expect(during).toBe(5_000);
    expect(remembered()).toBe(0);
  });
});

describe('the folder store: a PATCH answer for a node this client deleted', () => {
  it('does not list the node again for an answer newer than the row it held', async () => {
    // Arrange
    const held = heldRow('b.txt');
    const release = holdBack('PATCH', () => json({ ...held, name: 'renamed.txt', seq: 2 }));
    const renaming = folderStore.renameNode(held, 'renamed.txt');
    const deleted = await folderStore.deleteNode(held);

    // Act
    release();
    await renaming;

    // Assert
    expect(deleted.ok).toBe(true);
    expect(names()).toEqual(['b-folder', 'd.txt']);
  });
});

describe('the folder store: the same node id brought back after this client deleted it', () => {
  it('lists the node again for a pushed Change with a higher seq', async () => {
    // Arrange
    const held = heldRow('b.txt');
    await folderStore.deleteNode(held);

    // Act
    folderStore.upsert({ ...held, seq: held.seq + 1 });

    // Assert
    expect(names()).toEqual(['b-folder', 'b.txt', 'd.txt']);
  });

  it('lists the node again after a reload that returns it with a higher seq', async () => {
    // Arrange
    const held = heldRow('b.txt');
    await folderStore.deleteNode(held);
    Object.assign(server.nodes.get(held.node_id) ?? {}, { state: 'live', seq: held.seq + 1 });

    // Act
    await folderStore.reload();

    // Assert
    expect(names()).toEqual(['b-folder', 'b.txt', 'd.txt']);
  });
});
