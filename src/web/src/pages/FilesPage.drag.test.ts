import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer, type Node } from '../../tests/support/treeServer';
import { App } from '../app';
import { folderHref, folderStore, viewPreference } from '$lib/files';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';
import { transfer } from '$lib/transfer';

let server: TreeServer;
let stopRouter: () => void;
let photos: Node;
let inner: Node;

beforeEach(() => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  session.status = 'idle';
  session.account = null;
  folderStore.thumbs = {};
  localStorage.clear();
  viewPreference.mode = 'list';
  stopRouter = startRouter();
  photos = server.add(server.root, { name: 'Photos', kind: 'folder' });
  inner = server.add(photos, { name: 'Inner', kind: 'folder' });
  for (const name of ['a.txt', 'b.txt']) server.add(server.root, { name, kind: 'file' });
  server.add(photos, { name: 'deep.txt', kind: 'file' });
});
afterEach(() => {
  stopRouter();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** What a browser carries from the start of a drag to its drop. */
class Carried {
  private readonly data = new Map<string, string>();
  readonly items: unknown[] = [];
  effectAllowed = '';
  setDragImage = () => {};
  constructor(private readonly files: File[] = []) {
    for (const file of files) this.items.push({ kind: 'file', getAsFile: () => file });
  }
  get types() {
    return [...this.data.keys(), ...(this.files.length > 0 ? ['Files'] : [])];
  }
  setData(type: string, value: string) {
    this.data.set(type, value);
  }
  getData(type: string) {
    return this.data.get(type) ?? '';
  }
}

const row = (name: string) => screen.findByRole('row', { name });
async function open(path: string, first: string) {
  navigate(path, { replace: true });
  render(App);
  await row(first);
  await waitFor(() => expect(folderStore.trail[0]?.parent_id).toBeNull());
}
/** Drags `from` over `to` and lets go; answers whether the target took the drag. */
async function drag(from: Element, to: Element): Promise<boolean> {
  const dataTransfer = new Carried();
  // The browser starts no drag when the row refuses it.
  if (!(await fireEvent.dragStart(from, { dataTransfer }))) return false;
  const taken = !(await fireEvent.dragOver(to, { dataTransfer }));
  if (taken) await fireEvent.drop(to, { dataTransfer });
  await fireEvent.dragEnd(from, { dataTransfer });
  return taken;
}
const parentOf = (name: string) =>
  [...server.nodes.values()].find((node) => node.name === name)?.parent_id;

describe('dragging rows', () => {
  it('moves the whole selection to the folder it is dropped on', async () => {
    // Arrange
    await open('/', 'a.txt');
    await fireEvent.click(await row('a.txt'));
    await fireEvent.click(await row('b.txt'), { ctrlKey: true });

    // Act
    await drag(await row('b.txt'), await row('Photos'));

    // Assert
    await waitFor(() => expect(parentOf('a.txt')).toBe(photos.node_id));
    await waitFor(() => expect(parentOf('b.txt')).toBe(photos.node_id));
    await waitFor(() => expect(screen.queryByRole('row', { name: 'a.txt' })).toBeNull());
  });

  it('moves a row up when it is dropped on the path', async () => {
    // Arrange
    await open(folderHref(photos.node_id, null), 'deep.txt');
    const path = within(screen.getByRole('navigation', { name: 'Breadcrumb' }));

    // Act
    await drag(await row('deep.txt'), path.getByRole('link', { name: 'Files' }));

    // Assert
    await waitFor(() => expect(parentOf('deep.txt')).toBe(server.root.node_id));
  });

  it('refuses a folder on itself, a file as a target, and a vault', async () => {
    // Arrange
    server.add(server.root, { name: 'Secret', kind: 'folder', vault: true });
    await open('/', 'Secret');

    // Act
    const taken = [
      await drag(await row('Photos'), await row('Photos')),
      await drag(await row('a.txt'), await row('b.txt')),
      await drag(await row('a.txt'), await row('Secret')),
      await drag(await row('Secret'), await row('Photos')),
    ];

    // Assert
    expect(taken).toEqual([false, false, false, false]);
    expect(parentOf('a.txt')).toBe(server.root.node_id);
  });

  it('asks first when the folder is open to other people', async () => {
    // Arrange
    server.members.set(photos.node_id, [{ name: 'Kim', role: 'viewer' }]);
    await open('/', 'a.txt');

    // Act
    await drag(await row('a.txt'), await row('Photos'));

    // Assert
    const dialog = await screen.findByRole('dialog', { name: 'Move a.txt' });
    await waitFor(() => expect(dialog).toHaveTextContent('open to: Kim (can view)'));
    expect(parentOf('a.txt')).toBe(server.root.node_id);
  });
});

describe('dropping files of the computer', () => {
  it('uploads into the folder under the pointer, else into the open one, never beside a vault', async () => {
    // Arrange
    const enqueue = vi.spyOn(transfer, 'enqueueUpload').mockResolvedValue({ ok: true, value: [] });
    server.add(photos, { name: 'Secret', kind: 'folder', vault: true });
    await open(folderHref(photos.node_id, null), 'deep.txt');
    const drop = async (name: string) =>
      fireEvent.drop(await row(name), { dataTransfer: new Carried([new File(['x'], 'x.txt')]) });

    // Act
    await drop('Inner');
    await drop('deep.txt');
    await drop('Secret');

    // Assert
    await waitFor(() => expect(enqueue).toHaveBeenCalledTimes(2));
    expect(enqueue.mock.calls.map((call) => call[1])).toEqual([inner.node_id, photos.node_id]);
    expect(await screen.findByText(/Open the vault and drop them there/)).toBeVisible();
  });
});
