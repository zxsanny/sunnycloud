import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer } from '../../tests/support/treeServer';
import { App } from '../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';
import { transfer } from '$lib/transfer';

let server: TreeServer;
let stopRouter: () => void;

beforeEach(() => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  session.status = 'idle';
  session.account = null;
  folderStore.thumbs = {};
  localStorage.clear();
  stopRouter = startRouter();
  for (const name of ['a.txt', 'b.txt', 'c.txt']) server.add(server.root, { name, kind: 'file' });
  server.add(server.root, { name: 'Trips', kind: 'folder' });
});
afterEach(() => {
  stopRouter();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  transfer.jobs = [];
});

async function open(mode: 'list' | 'grid' = 'list', path = '/') {
  viewPreference.mode = mode;
  navigate(path, { replace: true });
  render(App);
  await screen.findByText('a.txt');
  return userEvent.setup();
}

const entry = (name: string) => {
  const found = [...document.querySelectorAll<HTMLElement>('[data-entry]')].find((item) =>
    item.textContent?.includes(name),
  );
  if (!found) throw new Error(`no entry ${name}`);
  return found;
};
/** False when the page took the click over, so that the browser shows no menu of its own. */
const rightClick = (target: HTMLElement) =>
  fireEvent.contextMenu(target, { button: 2, clientX: 40, clientY: 50 });
const selected = () => [...document.querySelectorAll('[data-entry][aria-selected="true"]')].length;
const items = () => within(screen.getByRole('menu')).getAllByRole('menuitem');

describe('the context menu of the Files page (AZ-4762)', () => {
  it.each(['list', 'grid'] as const)(
    'acts on the clicked entry alone when it was not selected: %s (AC-1)',
    async (mode) => {
      // Arrange
      const user = await open(mode);
      await user.click(entry('b.txt'));

      // Act
      const browserMenu = await rightClick(entry('a.txt'));

      // Assert
      expect(browserMenu).toBe(false);
      expect(await screen.findByRole('menu', { name: 'Actions for a.txt' })).toBeInTheDocument();
      expect(selected()).toBe(1);
      expect(items().map((item) => item.textContent?.trim())).toEqual([
        'Open',
        'Share…',
        'Download',
        'Zip…',
        'Version history…',
      ]);
    },
  );

  it.each(['list', 'grid'] as const)(
    'downloads every selected file and folder: %s (AC-1, AC-3, AC-5)',
    async (mode) => {
      // Arrange
      const download = vi
        .spyOn(transfer, 'downloadItems')
        .mockResolvedValue({ kind: 'VerifiedSaved' });
      const user = await open(mode);
      await user.click(entry('b.txt'));
      await user.keyboard('{Control>}');
      await user.click(entry('Trips'));
      await user.keyboard('{/Control}');

      // Act
      await rightClick(entry('b.txt'));
      const canOpen = screen.getByRole('menuitem', { name: 'Open' });

      // Assert
      expect(canOpen).toBeDisabled();
      await user.click(screen.getByRole('menuitem', { name: 'Download 2 items' }));
      const [nodes, shareId] = download.mock.calls[0] ?? [];
      expect(nodes?.map((node) => node.name).sort()).toEqual(['Trips', 'b.txt']);
      expect(shareId).toBeNull();
      expect(screen.queryByRole('menu')).toBeNull();
    },
  );

  it('shares every selected item in one dialog (AC-4)', async () => {
    // Arrange
    const user = await open();
    await user.click(entry('a.txt'));
    await user.keyboard('{Shift>}');
    await user.click(entry('c.txt'));
    await user.keyboard('{/Shift}');

    // Act
    await rightClick(entry('c.txt'));
    await user.click(screen.getByRole('menuitem', { name: 'Share 3 items…' }));

    // Assert
    expect(await screen.findByRole('dialog', { name: 'Share 3 items' })).toBeInTheDocument();
  });

  it('opens a folder like a double click (AC-3)', async () => {
    // Arrange
    const user = await open();

    // Act
    await rightClick(entry('Trips'));
    await user.click(screen.getByRole('menuitem', { name: 'Open' }));

    // Assert
    await waitFor(() => expect(location.pathname).toMatch(/^\/folders\//));
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('works from the keyboard and gives the focus back (AC-2)', async () => {
    // Arrange
    const user = await open();
    await user.click(entry('b.txt'));
    const before = document.activeElement;

    // Act
    // jsdom does not ask for a menu on this key, as a browser does.
    await user.keyboard('{Shift>}{F10}{/Shift}');
    await fireEvent.contextMenu(before as Element);
    await screen.findByRole('menu', { name: 'Actions for b.txt' });
    const first = document.activeElement?.textContent?.trim();
    await user.keyboard('{ArrowDown}');
    const second = document.activeElement?.textContent?.trim();
    await user.keyboard('{End}');
    const last = document.activeElement?.textContent?.trim();
    await user.keyboard('{Escape}');

    // Assert
    expect([first, second, last]).toEqual(['Open', 'Share…', 'Version history…']);
    expect(screen.queryByRole('menu')).toBeNull();
    expect(document.activeElement).toBe(before);
    expect(selected()).toBe(1);
  });

  it('closes on a click elsewhere and when the page has scrolled (AC-2)', async () => {
    // Arrange
    const user = await open();
    await user.click(entry('b.txt'));

    // Act
    await rightClick(entry('a.txt'));
    await fireEvent.pointerDown(document.body);
    const afterClick = screen.queryByRole('menu');
    await rightClick(entry('a.txt'));
    await fireEvent.scroll(window);
    const afterOldScroll = screen.queryByRole('menu');
    vi.stubGlobal('scrollY', 60);
    await fireEvent.scroll(window);

    // Assert
    expect(afterClick).toBeNull();
    expect(afterOldScroll).not.toBeNull();
    expect(document.activeElement).not.toBe(document.body);
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('offers no Share in a folder that somebody else shares (AC-7)', async () => {
    // Arrange
    const top = server.add(server.root, { name: 'From Kim', kind: 'folder' });
    server.add(top, { name: 'a.txt', kind: 'file' });
    top.parent_id = null;
    const shareId = server.share(top);
    await open('list', `/shared/${shareId}/${top.node_id}`);

    // Act
    await rightClick(entry('a.txt'));

    // Assert
    expect(items().map((item) => item.textContent?.trim())).toEqual(['Open', 'Download']);
  });

  it('says why a selection with a vault is neither shared nor downloaded (AC-8)', async () => {
    // Arrange
    server.add(server.root, { name: 'Safe', kind: 'folder', vault: true });
    const user = await open();
    await user.click(entry('a.txt'));
    await user.keyboard('{Control>}');
    await user.click(entry('Safe'));
    await user.keyboard('{/Control}');

    // Act
    await rightClick(entry('Safe'));

    // Assert
    for (const item of items()) expect(item).toBeDisabled();
    expect(screen.getByRole('menu')).toHaveTextContent('The selection has a vault.');
  });
});

describe('the menu of the empty space of a folder (AZ-4762)', () => {
  const region = () => screen.getByRole('region', { name: 'Files' });

  it.each(['list', 'grid'] as const)(
    'offers new documents and a new folder, and lets go of the selection: %s (AC-9)',
    async (mode) => {
      // Arrange
      const user = await open(mode);
      await user.click(entry('a.txt'));

      // Act
      const browserMenu = await rightClick(region());

      // Assert
      expect(browserMenu).toBe(false);
      expect(items().map((item) => item.textContent?.trim())).toEqual([
        'New Text Document',
        'New Docx Document',
        'New Excel Document',
        'New Folder',
      ]);
      expect(selected()).toBe(0);
    },
  );

  it('makes the document in the open folder and selects it (AC-10)', async () => {
    // Arrange
    const save = vi.spyOn(transfer, 'saveFile').mockImplementation(async (_, target) => {
      const parent = server.nodes.get(target.parentId);
      if (!parent) throw new Error('no such folder');
      const made = server.add(parent, { name: target.name, kind: 'file' });
      const revisionId = made.current_revision as string;
      return { ok: true, value: { nodeId: made.node_id, revisionId, conflictCopy: false } };
    });
    const user = await open();
    await rightClick(region());

    // Act
    await user.click(screen.getByRole('menuitem', { name: 'New Docx Document' }));
    const field = await screen.findByLabelText('File name');
    const start = (field as HTMLInputElement).value;
    await waitFor(() => expect(field).toHaveFocus());
    await user.keyboard('Letter{Enter}');

    // Assert
    expect(start).toBe('New Docx Document.docx');
    await waitFor(() => expect(entry('Letter.docx')).toHaveAttribute('aria-selected', 'true'));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(save.mock.calls[0]?.[1]).toEqual({
      shareId: null,
      parentId: server.root.node_id,
      name: 'Letter.docx',
    });
  });

  it('keeps the dialog and sends nothing when the name is taken (AC-10)', async () => {
    // Arrange
    const save = vi.spyOn(transfer, 'saveFile');
    const user = await open();
    await rightClick(region());

    // Act
    await user.click(screen.getByRole('menuitem', { name: 'New Text Document' }));
    const field = await screen.findByLabelText('File name');
    await user.clear(field);
    await user.type(field, 'A.txt{Enter}');

    // Assert
    expect(
      await screen.findByText('A file or folder with this name already exists here.'),
    ).toBeVisible();
    expect(save).not.toHaveBeenCalled();
  });

  it('makes a folder (AC-9)', async () => {
    // Arrange
    const user = await open();
    await rightClick(region());

    // Act
    await user.click(screen.getByRole('menuitem', { name: 'New Folder' }));
    await user.type(await screen.findByLabelText('Folder name'), 'Bills{Enter}');

    // Assert
    await waitFor(() => expect(entry('Bills')).toHaveAttribute('aria-selected', 'true'));
  });

  it("keeps the browser's menu where the person may only view (AC-11)", async () => {
    // Arrange
    const top = server.add(server.root, { name: 'From Kim', kind: 'folder' });
    server.add(top, { name: 'a.txt', kind: 'file' });
    top.parent_id = null;
    await open('list', `/shared/${server.share(top)}/${top.node_id}`);

    // Act
    const browserMenu = await rightClick(screen.getByRole('region', { name: 'Shared folder' }));

    // Assert
    expect(browserMenu).toBe(true);
    expect(screen.queryByRole('menu')).toBeNull();
  });
});
