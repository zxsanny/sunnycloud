import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { problem } from '../../tests/support/http';
import { TreeServer, type Node } from '../../tests/support/treeServer';
import { App } from '../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';

let server: TreeServer;
let stopRouter: () => void;

function open(path = '/') {
  navigate(path, { replace: true });
  return render(App);
}

beforeEach(() => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  session.status = 'idle';
  session.account = null;
  folderStore.thumbs = {};
  localStorage.clear();
  viewPreference.mode = 'list';
  stopRouter = startRouter();
});
afterEach(() => {
  stopRouter();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const rowNamed = (name: string) => screen.getByText(name).closest('tr') as HTMLElement;
const patches = () => server.requests.filter((r) => r.method === 'PATCH');

async function openRowMenu(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(screen.getByRole('button', { name: `Actions for ${name}` }));
  return screen.getByRole('menu', { name: `Actions for ${name}` });
}

/**
 * `PATCH /nodes/{id}` on the fake tree (the shared TreeServer has no route for it): applies `name` and `parent_id`
 * like the server, with its refusals for a taken name and a missing node, or answers `refusal` when one is given.
 */
function servePatch(refusal?: { status: number; code: string }) {
  server.intercept = (method, path) => {
    if (method !== 'PATCH') return undefined;
    if (refusal) return problem(refusal.status, refusal.code);
    const node = server.nodes.get(path.split('/').pop() ?? '');
    if (!node || node.state !== 'live') return problem(404, 'not_found');
    const body = server.requests.at(-1)?.body as { name?: string; parent_id?: string };
    const name = body.name ?? node.name;
    const parent = body.parent_id ?? node.parent_id ?? '';
    if (server.childrenOf(parent).some((n) => n.name === name && n.node_id !== node.node_id))
      return problem(409, 'name_conflict');
    Object.assign(node, { name, parent_id: parent, seq: node.seq + 1 });
    return Response.json(node);
  };
}

describe('the file browser: folders and deleting', () => {
  it('creates a folder and shows it', async () => {
    // Arrange
    const user = userEvent.setup();
    open();
    await screen.findByText('This folder is empty');

    // Act
    await user.click(screen.getByRole('button', { name: 'New folder' }));
    await user.type(screen.getByLabelText('Folder name'), 'Trips');
    await user.click(screen.getByRole('button', { name: 'Create' }));

    // Assert
    expect(await screen.findByRole('link', { name: 'Trips' })).toBeInTheDocument();
    expect(
      server.requests.filter((r) => r.method === 'POST' && r.path === '/api/v1/nodes'),
    ).toHaveLength(1);
  });

  it('shows the refusal under the field when the name is taken and creates nothing', async () => {
    // Arrange
    server.add(server.root, { name: 'Trips', kind: 'folder' });
    const user = userEvent.setup();
    open();
    await screen.findByText('Trips');

    // Act
    await user.click(screen.getByRole('button', { name: 'New folder' }));
    await user.type(screen.getByLabelText('Folder name'), 'Trips');
    await user.click(screen.getByRole('button', { name: 'Create' }));

    // Assert
    expect(
      await screen.findByText('A file or folder with this name already exists here.'),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Folder name')).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getAllByRole('link', { name: 'Trips' })).toHaveLength(1);
  });

  it('deletes a file only after the inline confirmation, with its revision as the base', async () => {
    // Arrange
    const file = server.add(server.root, { name: 'old.txt', kind: 'file' });
    const user = userEvent.setup();
    open();
    await screen.findByText('old.txt');

    // Act
    const menu = await openRowMenu(user, 'old.txt');
    await user.click(within(menu).getByRole('menuitem', { name: 'Delete' }));
    expect(server.requests.some((r) => r.method === 'DELETE')).toBe(false);
    await user.click(
      within(screen.getByRole('group', { name: 'Confirm delete' })).getByRole('button', {
        name: 'Delete',
      }),
    );

    // Assert
    await waitFor(() => expect(screen.queryByText('old.txt')).toBeNull());
    const call = server.requests.find((r) => r.method === 'DELETE');
    expect(call?.query.get('base_revision')).toBe(file.current_revision);
  });

  it('keeps the row when the confirmation is cancelled', async () => {
    // Arrange
    server.add(server.root, { name: 'keep.txt', kind: 'file' });
    const user = userEvent.setup();
    open();
    await screen.findByText('keep.txt');

    // Act
    const menu = await openRowMenu(user, 'keep.txt');
    await user.click(within(menu).getByRole('menuitem', { name: 'Delete' }));
    await user.click(screen.getByRole('button', { name: 'Cancel' }));

    // Assert
    expect(screen.getByText('keep.txt')).toBeInTheDocument();
    expect(server.requests.some((r) => r.method === 'DELETE')).toBe(false);
  });

  it('shows the refusal next to the item and leaves the listing unchanged', async () => {
    // Arrange
    server.add(server.root, { name: 'busy.txt', kind: 'file' });
    server.intercept = (method) =>
      method === 'DELETE'
        ? Response.json(
            { code: 'edited_since', status: 409, title: 'x', type: 'x', request_id: 'r' },
            { status: 409 },
          )
        : undefined;
    const user = userEvent.setup();
    open();
    await screen.findByText('busy.txt');

    // Act
    const menu = await openRowMenu(user, 'busy.txt');
    await user.click(within(menu).getByRole('menuitem', { name: 'Delete' }));
    await user.click(screen.getByRole('button', { name: 'Delete' }));

    // Assert
    expect(await within(rowNamed('busy.txt')).findByRole('alert')).toHaveTextContent(
      'This file changed elsewhere',
    );
    expect(folderStore.items.map((i) => i.name)).toEqual(['busy.txt']);
  });
});

describe('the file browser: rename and move', () => {
  it('renames a file with one call and shows the server name at its sorted place', async () => {
    // Arrange
    servePatch();
    server.add(server.root, { name: 'b.txt', kind: 'file' });
    const file = server.add(server.root, { name: 'z.txt', kind: 'file' });
    const user = userEvent.setup();
    open();
    await screen.findByText('z.txt');

    // Act
    const menu = await openRowMenu(user, 'z.txt');
    await user.click(within(menu).getByRole('menuitem', { name: 'Rename…' }));
    const dialog = screen.getByRole('dialog', { name: 'Rename z.txt' });
    const field = within(dialog).getByLabelText('New name');
    await user.clear(field);
    await user.type(field, 'a.txt');
    await user.click(within(dialog).getByRole('button', { name: 'Rename' }));

    // Assert
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(patches()).toHaveLength(1);
    expect(patches()[0]?.path).toBe(`/api/v1/nodes/${file.node_id}`);
    expect(patches()[0]?.body).toEqual({ name: 'a.txt' });
    expect(folderStore.items.map((i) => i.name)).toEqual(['a.txt', 'b.txt']);
    expect(screen.queryByText('z.txt')).toBeNull();
  });

  it('shows a refused rename under the field and keeps the listing', async () => {
    // Arrange
    servePatch();
    server.add(server.root, { name: 'taken.txt', kind: 'file' });
    server.add(server.root, { name: 'mine.txt', kind: 'file' });
    const user = userEvent.setup();
    open();
    await screen.findByText('mine.txt');

    // Act
    const menu = await openRowMenu(user, 'mine.txt');
    await user.click(within(menu).getByRole('menuitem', { name: 'Rename…' }));
    const dialog = screen.getByRole('dialog', { name: 'Rename mine.txt' });
    const field = within(dialog).getByLabelText('New name');
    await user.clear(field);
    await user.type(field, 'taken.txt');
    await user.click(within(dialog).getByRole('button', { name: 'Rename' }));

    // Assert
    expect(
      await within(dialog).findByText('A file or folder with this name already exists here.'),
    ).toBeInTheDocument();
    expect(field).toHaveAttribute('aria-invalid', 'true');
    expect(patches()).toHaveLength(1);
    expect(folderStore.items.map((i) => i.name)).toEqual(['mine.txt', 'taken.txt']);
  });

  it.each([
    { status: 422, code: 'invalid_name', text: 'This name is not allowed.' },
    { status: 404, code: 'not_found', text: 'This item no longer exists.' },
  ])('shows the $code refusal of a rename in words', async ({ status, code, text }) => {
    // Arrange
    servePatch({ status, code });
    server.add(server.root, { name: 'x.txt', kind: 'file' });
    const user = userEvent.setup();
    open();
    await screen.findByText('x.txt');

    // Act
    await user.click(
      within(await openRowMenu(user, 'x.txt')).getByRole('menuitem', { name: 'Rename…' }),
    );
    const dialog = screen.getByRole('dialog', { name: 'Rename x.txt' });
    await user.type(within(dialog).getByLabelText('New name'), '2');
    await user.click(within(dialog).getByRole('button', { name: 'Rename' }));

    // Assert
    expect(await within(dialog).findByText(text)).toBeInTheDocument();
    expect(folderStore.items.map((i) => i.name)).toEqual(['x.txt']);
  });

  it('moves a file into a folder chosen in the picker with one call, and the row leaves the listing', async () => {
    // Arrange
    servePatch();
    const target = server.add(server.root, { name: 'a', kind: 'folder' });
    server.add(target, { name: 'inner', kind: 'folder' });
    const file = server.add(server.root, { name: 'move-me.txt', kind: 'file' });
    const user = userEvent.setup();
    open();
    await screen.findByText('move-me.txt');

    // Act
    await user.click(
      within(await openRowMenu(user, 'move-me.txt')).getByRole('menuitem', { name: 'Move to…' }),
    );
    const dialog = screen.getByRole('dialog', { name: 'Move move-me.txt' });
    expect(within(dialog).getByRole('button', { name: 'Move here' })).toBeDisabled();
    await user.click(await within(dialog).findByRole('button', { name: 'a' }));
    expect(await within(dialog).findByRole('button', { name: 'inner' })).toBeInTheDocument();
    await user.click(within(dialog).getByRole('button', { name: 'Move here' }));

    // Assert
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(patches()).toHaveLength(1);
    expect(patches()[0]?.body).toEqual({ parent_id: target.node_id });
    expect(folderStore.items.map((i) => i.name)).toEqual(['a']);
    expect(server.nodes.get(file.node_id)?.parent_id).toBe(target.node_id);
  });

  it('offers no folder that is being moved as a target', async () => {
    // Arrange
    servePatch();
    server.add(server.root, { name: 'keep', kind: 'folder' });
    server.add(server.root, { name: 'moving', kind: 'folder' });
    const user = userEvent.setup();
    open();
    await screen.findByText('moving');

    // Act
    await user.click(
      within(await openRowMenu(user, 'moving')).getByRole('menuitem', { name: 'Move to…' }),
    );

    // Assert
    const dialog = screen.getByRole('dialog', { name: 'Move moving' });
    expect(await within(dialog).findByRole('button', { name: 'keep' })).toBeInTheDocument();
    expect(within(dialog).queryByRole('button', { name: 'moving' })).toBeNull();
  });

  it('shows a refused move next to the row and keeps the listing', async () => {
    // Arrange
    servePatch({ status: 409, code: 'name_conflict' });
    server.add(server.root, { name: 'a', kind: 'folder' });
    server.add(server.root, { name: 'twin.txt', kind: 'file' });
    const user = userEvent.setup();
    open();
    await screen.findByText('twin.txt');

    // Act
    await user.click(
      within(await openRowMenu(user, 'twin.txt')).getByRole('menuitem', { name: 'Move to…' }),
    );
    const dialog = screen.getByRole('dialog', { name: 'Move twin.txt' });
    await user.click(await within(dialog).findByRole('button', { name: 'a' }));
    await user.click(within(dialog).getByRole('button', { name: 'Move here' }));

    // Assert
    expect(await within(rowNamed('twin.txt')).findByRole('alert')).toHaveTextContent(
      'That folder already has an item with this name.',
    );
    expect(folderStore.items.map((i) => i.name)).toEqual(['a', 'twin.txt']);
  });

  it('closes the row menu with Escape and gives the focus back to its button', async () => {
    // Arrange
    server.add(server.root, { name: 'menu.txt', kind: 'file' });
    const user = userEvent.setup();
    open();
    await screen.findByText('menu.txt');
    await openRowMenu(user, 'menu.txt');
    expect(screen.getByRole('menuitem', { name: 'Download' })).toHaveFocus();

    // Act
    await user.keyboard('{ArrowDown}');
    expect(screen.getByRole('menuitem', { name: 'Share link…' })).toHaveFocus();
    await user.keyboard('{Escape}');

    // Assert
    expect(screen.queryByRole('menu')).toBeNull();
    expect(screen.getByRole('button', { name: 'Actions for menu.txt' })).toHaveFocus();
  });
});

describe('the file browser: selection of loaded rows', () => {
  function addMany(count: number): Node[] {
    return Array.from({ length: count }, (_, i) =>
      server.add(server.root, { name: `s-${String(i).padStart(4, '0')}`, kind: 'file' }),
    );
  }

  it('offers no control that selects rows that are not loaded', async () => {
    // Arrange
    addMany(300);

    // Act
    open();
    await screen.findByText('s-0000');

    // Assert
    const table = screen.getByRole('table');
    expect(table.querySelector('thead input')).toBeNull();
    expect(screen.queryByRole('button', { name: /select all/i })).toBeNull();
    expect(screen.queryByRole('checkbox', { name: /select all/i })).toBeNull();
    expect(folderStore.next).not.toBeNull();
    expect(table.querySelectorAll('input[type="checkbox"]').length).toBe(
      document.querySelectorAll('[data-entry]').length,
    );
  });

  it('deletes only the ticked loaded rows, one call each, after the inline confirmation', async () => {
    // Arrange
    const nodes = addMany(300);
    const user = userEvent.setup();
    open();
    await screen.findByText('s-0000');

    // Act
    await user.click(screen.getByRole('checkbox', { name: 'Select s-0001' }));
    await user.click(screen.getByRole('checkbox', { name: 'Select s-0003' }));
    const bar = screen.getByRole('toolbar', { name: 'Selected items' });
    expect(bar).toHaveTextContent('2 items selected');
    await user.click(within(bar).getByRole('button', { name: 'Delete' }));
    expect(server.requests.some((r) => r.method === 'DELETE')).toBe(false);
    await user.click(
      within(screen.getByRole('group', { name: 'Confirm delete of the selection' })).getByRole(
        'button',
        { name: 'Delete' },
      ),
    );

    // Assert
    await waitFor(() => expect(screen.queryByText('s-0003')).toBeNull());
    const deleted = server.requests.filter((r) => r.method === 'DELETE').map((r) => r.path);
    expect(deleted).toEqual([
      `/api/v1/nodes/${nodes[1]?.node_id}`,
      `/api/v1/nodes/${nodes[3]?.node_id}`,
    ]);
    expect(screen.queryByRole('toolbar', { name: 'Selected items' })).toBeNull();
  });

  it('moves only the ticked rows that are still loaded', async () => {
    // Arrange
    servePatch();
    const target = server.add(server.root, { name: 'a-target', kind: 'folder' });
    const nodes = addMany(3);
    const user = userEvent.setup();
    open();
    await screen.findByText('s-0000');
    await user.click(screen.getByRole('checkbox', { name: 'Select s-0000' }));
    await user.click(screen.getByRole('checkbox', { name: 'Select s-0002' }));
    folderStore.remove(nodes[2]?.node_id ?? '');

    // Act
    const bar = await screen.findByRole('toolbar', { name: 'Selected items' });
    await waitFor(() => expect(bar).toHaveTextContent('1 item selected'));
    await user.click(within(bar).getByRole('button', { name: 'Move to…' }));
    const dialog = screen.getByRole('dialog', { name: 'Move s-0000' });
    await user.click(await within(dialog).findByRole('button', { name: 'a-target' }));
    await user.click(within(dialog).getByRole('button', { name: 'Move here' }));

    // Assert
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(patches().map((r) => [r.path, r.body])).toEqual([
      [`/api/v1/nodes/${nodes[0]?.node_id}`, { parent_id: target.node_id }],
    ]);
  });
});
