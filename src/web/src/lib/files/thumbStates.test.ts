// AZ-3945 (amended 2026-11-20): thumbnail states come as pushed frames; REST asks only on first load and as the one
// catch-up after a reconnect, each time in one request for all the hashes it needs.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json } from '../../../tests/support/http';
import { TreeServer, makeNode, type Node } from '../../../tests/support/treeServer';
import { folderStore } from './folder.svelte';

let server: TreeServer;

const hashOf = (node: Node) => node.content_hash as string;
const stateCalls = () =>
  server.requests.filter((r) => r.method === 'POST' && r.path === '/api/v1/thumbnail-states');
const askedFor = (at: number) =>
  [...(stateCalls()[at]?.body as { content_hashes: string[] }).content_hashes].sort();

function file(name: string, media: string, state?: string): Node {
  const node = server.add(server.root, { name, kind: 'file', media_type: media });
  if (state) server.thumbStates[hashOf(node)] = state;
  return node;
}

beforeEach(() => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  folderStore.thumbs = {};
});
afterEach(() => vi.unstubAllGlobals());

describe('thumbnail states: first load', () => {
  it('asks once for all previewable files of the page, whatever their number', async () => {
    // Arrange
    const photos = Array.from({ length: 60 }, (_, i) =>
      file(`p-${String(i).padStart(2, '0')}.jpg`, 'image/jpeg', 'pending'),
    );
    file('doc.pdf', 'application/pdf');
    server.add(server.root, { name: 'folder', kind: 'folder' });

    // Act
    await folderStore.open(null);

    // Assert
    await vi.waitFor(() => expect(stateCalls()).toHaveLength(1));
    expect(askedFor(0)).toEqual(photos.map(hashOf).sort());
  });

  it('keeps each state the server gives, and shows a hash the server leaves out as no preview', async () => {
    // Arrange
    const ready = file('a.jpg', 'image/jpeg', 'ready');
    const pending = file('b.jpg', 'image/jpeg', 'pending');
    const failed = file('c.jpg', 'image/jpeg', 'failed');
    const noJob = file('d.jpg', 'image/jpeg');

    // Act
    await folderStore.open(null);

    // Assert
    await vi.waitFor(() => expect(folderStore.thumbs[hashOf(noJob)]).toBe('none'));
    expect(folderStore.thumbs[hashOf(ready)]).toBe('ready');
    expect(folderStore.thumbs[hashOf(pending)]).toBe('pending');
    expect(folderStore.thumbs[hashOf(failed)]).toBe('failed');
  });
});

describe('thumbnail states: a push that arrives while an answer is on its way', () => {
  /** Holds the next answer to `POST /thumbnail-states` back; the returned function lets it go. */
  function holdAnswer(states: Record<string, string>) {
    let release = () => {};
    const held = new Promise<Response>((resolve) => {
      release = () => resolve(json({ states }));
    });
    server.intercept = (_method, path) => (path === '/api/v1/thumbnail-states' ? held : undefined);
    return () => release();
  }

  it('keeps the pushed state when the older answer of the first load still says pending', async () => {
    // Arrange
    const photo = file('a.jpg', 'image/jpeg');
    const other = file('b.jpg', 'image/jpeg');
    const release = holdAnswer({ [hashOf(photo)]: 'pending', [hashOf(other)]: 'failed' });
    await folderStore.open(null);
    await vi.waitFor(() => expect(stateCalls()).toHaveLength(1));

    // Act
    folderStore.setThumbState(hashOf(photo), 'ready');
    release();

    // Assert
    await vi.waitFor(() => expect(folderStore.thumbs[hashOf(other)]).toBe('failed'));
    expect(folderStore.thumbs[hashOf(photo)]).toBe('ready');
  });

  it('keeps the pushed state when the older answer of the catch-up still says pending', async () => {
    // Arrange
    const photo = file('a.jpg', 'image/jpeg', 'pending');
    await folderStore.open(null);
    await vi.waitFor(() => expect(folderStore.thumbs[hashOf(photo)]).toBe('pending'));
    const release = holdAnswer({ [hashOf(photo)]: 'pending' });
    const caughtUp = folderStore.refreshPendingThumbs();

    // Act
    folderStore.setThumbState(hashOf(photo), 'ready');
    release();
    await caughtUp;

    // Assert
    expect(folderStore.thumbs[hashOf(photo)]).toBe('ready');
  });
});

describe('thumbnail states: the catch-up after a reconnect', () => {
  it('asks once, for the pending hashes only, and applies the answer in place', async () => {
    // Arrange
    file('a.jpg', 'image/jpeg', 'ready');
    const late = file('b.jpg', 'image/jpeg', 'pending');
    const slow = file('c.mov', 'video/quicktime', 'pending');
    file('d.jpg', 'image/jpeg', 'failed');
    file('e.jpg', 'image/jpeg');
    file('f.pdf', 'application/pdf');
    await folderStore.open(null);
    await vi.waitFor(() => expect(stateCalls()).toHaveLength(1));
    server.thumbStates[hashOf(late)] = 'ready';

    // Act
    await folderStore.refreshPendingThumbs();

    // Assert
    expect(stateCalls()).toHaveLength(2);
    expect(askedFor(1)).toEqual([hashOf(late), hashOf(slow)].sort());
    expect(folderStore.thumbs[hashOf(late)]).toBe('ready');
    expect(folderStore.thumbs[hashOf(slow)]).toBe('pending');
  });

  it('sends nothing when no preview is pending: failed and none are never asked again', async () => {
    // Arrange
    file('a.jpg', 'image/jpeg', 'ready');
    file('b.jpg', 'image/jpeg', 'failed');
    file('c.jpg', 'image/jpeg');
    file('d.pdf', 'application/pdf');
    await folderStore.open(null);
    await vi.waitFor(() => expect(stateCalls()).toHaveLength(1));

    // Act
    await folderStore.refreshPendingThumbs();

    // Assert
    expect(stateCalls()).toHaveLength(1);
  });
});

describe('thumbnail states: a file that appears live', () => {
  it('is pending with no request, and turns ready by the pushed state', async () => {
    // Arrange
    await folderStore.open(null);
    const before = stateCalls().length;
    const arrived = makeNode({
      name: 'new.jpg',
      kind: 'file',
      media_type: 'image/jpeg',
      parent_id: server.root.node_id,
      seq: 9,
    });

    // Act
    folderStore.upsert(arrived);
    const pendingAfterRow = folderStore.thumbs[hashOf(arrived)];
    folderStore.setThumbState(hashOf(arrived), 'ready');

    // Assert
    expect(pendingAfterRow).toBe('pending');
    expect(folderStore.thumbs[hashOf(arrived)]).toBe('ready');
    expect(stateCalls()).toHaveLength(before);
  });

  it('gets no state at all for a kind without a preview', async () => {
    // Arrange
    await folderStore.open(null);
    const arrived = makeNode({
      name: 'page.html',
      kind: 'file',
      media_type: 'text/html',
      parent_id: server.root.node_id,
      seq: 9,
    });

    // Act
    folderStore.upsert(arrived);

    // Assert
    expect(folderStore.thumbs[hashOf(arrived)]).toBeUndefined();
  });
});
