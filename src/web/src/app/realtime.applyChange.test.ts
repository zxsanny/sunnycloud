import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer, makeNode } from '../../tests/support/treeServer';
import { applyChange } from './realtime';
import { folderStore } from '$lib/files';
import type { ChangeFrame } from '$lib/realtime';

// AZ-4418: a pushed Change that moves a node out of the open folder records its feed position, so an older answer for
// that node (a rename's PATCH answer still on its way) does not bring the row back.
let server: TreeServer;

beforeEach(async () => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  await folderStore.open(null);
});
afterEach(() => vi.unstubAllGlobals());

const OTHER_FOLDER = '0190eeee-0000-7000-8000-0000000000aa';

function change(nodeId: string, seq: number, over: Partial<ChangeFrame> = {}): ChangeFrame {
  return {
    type: 'change',
    epoch: 1n,
    seq: BigInt(seq),
    nodeId,
    nodeKind: 'file',
    thumb: 'none',
    name: 'moving.txt',
    parentId: server.root.node_id,
    revisionId: '0190cccc-0000-7000-8000-000000000001',
    size: 10n,
    contentHash: null,
    mediaType: null,
    deleted: false,
    end: true,
    ...over,
  };
}

describe('a pushed Change that moves a node away', () => {
  it('keeps an older answer for that node from listing it again', () => {
    // Arrange
    const node = makeNode({
      name: 'moving.txt',
      kind: 'file',
      parent_id: server.root.node_id,
      seq: 5,
    });
    folderStore.upsert(node);
    applyChange(change(node.node_id, 9, { parentId: OTHER_FOLDER }));

    // Act
    folderStore.upsert({ ...node, name: 'renamed.txt', seq: 8 });

    // Assert
    expect(folderStore.items.map((item) => item.node_id)).not.toContain(node.node_id);
  });

  it('lists the node again for a newer Change that brings it back', () => {
    // Arrange
    const node = makeNode({
      name: 'moving.txt',
      kind: 'file',
      parent_id: server.root.node_id,
      seq: 5,
    });
    folderStore.upsert(node);
    applyChange(change(node.node_id, 9, { parentId: OTHER_FOLDER }));

    // Act
    applyChange(change(node.node_id, 10));

    // Assert
    expect(folderStore.items.map((item) => item.node_id)).toContain(node.node_id);
  });
});

describe('Changes for nodes of other folders', () => {
  it('leave the removal memory empty while nothing is in flight', () => {
    // Arrange
    const frames = Array.from({ length: 10_000 }, (_, i) =>
      change(`0190ffff-0000-7000-8000-${String(i).padStart(12, '0')}`, 100 + i, {
        parentId: OTHER_FOLDER,
      }),
    );

    // Act
    for (const frame of frames) applyChange(frame);

    // Assert
    expect((folderStore as unknown as { removedAt: Map<string, number> }).removedAt.size).toBe(0);
  });
});
