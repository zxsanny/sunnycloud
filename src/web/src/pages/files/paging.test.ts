import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer, makeNode, type Node } from '../../../tests/support/treeServer';
import { folderStore } from '$lib/files';

// The page merging the file browser relies on (AZ-3938 AC-1): the store's pages by the server's cursor, with the
// server answering scripted pages that overlap and that come back empty while more follow.
let server: TreeServer;

const file = (name: string) => makeNode({ name, kind: 'file' });

/** Answers `GET /children` with the given pages in order: `[items, next]` each. */
function script(pages: [Node[], string | null][]) {
  let at = 0;
  server.intercept = (method, path) => {
    if (method !== 'GET' || !path.endsWith('/children')) return undefined;
    const [items, next] = pages[at] ?? [[], null];
    at += 1;
    const parent = server.root.node_id;
    return Response.json({ items: items.map((n) => ({ ...n, parent_id: parent })), next });
  };
}

beforeEach(() => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  folderStore.thumbs = {};
});
afterEach(() => vi.unstubAllGlobals());

describe('the folder pages merged by cursor', () => {
  it('keeps each entry once and in order when pages overlap or come back empty', async () => {
    // Arrange
    const [a, b, c, d, e] = ['a', 'b', 'c', 'd', 'e'].map(file) as [Node, Node, Node, Node, Node];
    script([
      [[a, b], 'k1'],
      [[b, c], 'k2'],
      [[], 'k3'],
      [[c, d, e], null],
    ]);
    await folderStore.open(null);

    // Act
    while (folderStore.next !== null) await folderStore.loadMore();

    // Assert
    expect(folderStore.items.map((n) => n.name)).toEqual(['a', 'b', 'c', 'd', 'e']);
    const cursors = server.requests
      .filter((r) => r.path.endsWith('/children'))
      .map((r) => r.query.get('after'));
    expect(cursors).toEqual([null, 'k1', 'k2', 'k3']);
  });

  it('drops tombstones a page carries', async () => {
    // Arrange
    const gone = { ...file('gone'), state: 'tombstone' as const };
    script([
      [[file('kept')], 'k1'],
      [[gone, file('last')], null],
    ]);
    await folderStore.open(null);

    // Act
    await folderStore.loadMore();

    // Assert
    expect(folderStore.items.map((n) => n.name)).toEqual(['kept', 'last']);
  });

  it('keeps the loaded rows and the cursor when a page fails, and resumes from that cursor', async () => {
    // Arrange
    script([[[file('one')], 'k1']]);
    await folderStore.open(null);
    server.intercept = () => Response.json({ code: 'internal', status: 500 }, { status: 500 });
    await folderStore.loadMore();
    script([[[file('two')], null]]);

    // Act
    await folderStore.loadMore();

    // Assert
    expect(folderStore.items.map((n) => n.name)).toEqual(['one', 'two']);
    const cursors = server.requests
      .filter((r) => r.path.endsWith('/children'))
      .map((r) => r.query.get('after'));
    expect(cursors).toEqual([null, 'k1', 'k1']);
  });
});

/** A `GET /children` answer the test releases itself. */
function held(items: Node[], next: string | null) {
  let release: () => void = () => undefined;
  const gate = new Promise<void>((resolve) => (release = resolve));
  const answer = gate.then(() =>
    Response.json({ items: items.map((n) => ({ ...n, parent_id: server.root.node_id })), next }),
  );
  return { answer, release };
}

/** Like `script`, but an entry may be a held answer. */
function scriptWith(pages: ([Node[], string | null] | Promise<Response>)[]) {
  let at = 0;
  server.intercept = (method, path) => {
    if (method !== 'GET' || !path.endsWith('/children')) return undefined;
    const page = pages[at] ?? [[], null];
    at += 1;
    if (page instanceof Promise) return page;
    const [items, next] = page;
    return Response.json({
      items: items.map((n) => ({ ...n, parent_id: server.root.node_id })),
      next,
    });
  };
}

const afters = () =>
  server.requests.filter((r) => r.path.endsWith('/children')).map((r) => r.query.get('after'));

describe('a page answer that arrives for a listing that was replaced', () => {
  it('does not block paging in a folder opened while a page was loading', async () => {
    // Arrange
    const sub = server.add(server.root, { name: 'sub', kind: 'folder' });
    const late = held([file('late')], 'k-late');
    scriptWith([[[file('a')], 'k1'], late.answer, [[file('x')], 'k9'], [[file('y')], null]]);
    await folderStore.open(null);
    const pending = folderStore.loadMore();
    await folderStore.open(sub.node_id);

    // Act
    late.release();
    await pending;
    await folderStore.loadMore();

    // Assert
    expect(afters()).toEqual([null, 'k1', null, 'k9']);
    expect(folderStore.items.map((n) => n.name)).toEqual(['x', 'y']);
    expect(folderStore.loadingMore).toBe(false);
  });

  it('drops a later page that lands after a reload replaced the first page, so no page is skipped', async () => {
    // Arrange
    const third = held([file('e')], 'k3');
    scriptWith([
      [[file('a'), file('b')], 'k1'],
      [[file('c')], 'k2'],
      third.answer,
      [[file('a'), file('b')], 'k1'],
      [[file('c')], 'k2'],
    ]);
    await folderStore.open(null);
    await folderStore.loadMore();
    const pending = folderStore.loadMore();
    await folderStore.reload();

    // Act
    third.release();
    await pending;
    await folderStore.loadMore();

    // Assert
    expect(afters()).toEqual([null, 'k1', 'k2', null, 'k1']);
    expect(folderStore.items.map((n) => n.name)).toEqual(['a', 'b', 'c']);
    expect(folderStore.next).toBe('k2');
  });
});
