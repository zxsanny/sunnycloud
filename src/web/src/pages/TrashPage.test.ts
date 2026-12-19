import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, problem } from '../../tests/support/http';
import { TreeServer } from '../../tests/support/treeServer';
import { App } from '../app';
import type { TrashItem } from '$lib/api';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';
import { trash } from '$lib/trash';

let server: TreeServer;
let stopRouter: () => void;
/** The fake trash: the server's answers to the trash routes (the shared TreeServer has none). */
let items: TrashItem[];

const item = (name: string, extra: Partial<TrashItem> = {}): TrashItem => ({
  node_id: `id-${name}`,
  parent_id: 'folder-docs',
  kind: 'file',
  name,
  size: 2048,
  deleted_at: '2026-12-18T10:00:00.000000Z',
  restorable_until: '2027-01-17T10:00:00.000000Z',
  vault: false,
  ...extra,
});

beforeEach(() => {
  server = new TreeServer();
  items = [item('report.pdf'), item('Vault', { kind: 'folder', size: null, vault: true })];
  server.intercept = (method, path) => {
    if (!path.startsWith('/api/v1/trash-items')) return undefined;
    const id = path.split('/')[4];
    if (method === 'GET') return json({ items, next: null });
    if (method === 'POST' && id === 'id-report.pdf') {
      items = items.filter((each) => each.node_id !== id);
      return json({
        node_id: id,
        parent_id: 'folder-restored',
        name: 'report.pdf',
        placement: 'restored',
        nodes: 1,
      });
    }
    if (method === 'POST') return problem(507, 'quota_exceeded');
    if (method === 'DELETE' && id !== undefined) {
      items = items.filter((each) => each.node_id !== id);
      return new Response(null, { status: 204 });
    }
    if (method === 'DELETE') {
      const erased = items.length;
      items = [];
      return json({ erased });
    }
    return undefined;
  };
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  session.status = 'idle';
  session.account = null;
  trash.items = [];
  trash.status = 'loading';
  localStorage.clear();
  stopRouter = startRouter();
});
afterEach(() => {
  stopRouter();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function open() {
  navigate('/trash', { replace: true });
  return render(App);
}
const rowOf = (name: string) => screen.getByRole('row', { name });
const calls = (method: string) =>
  server.requests.filter((r) => r.method === method && r.path.startsWith('/api/v1/trash-items'));

describe('the Trash page (AZ-4700)', () => {
  it('lists what was deleted, the vault as a vault', async () => {
    // Arrange
    open();

    // Act
    await screen.findByRole('row', { name: 'report.pdf' });

    // Assert
    expect(within(rowOf('Vault')).getByText('Your vault, with everything in it')).toBeVisible();
    expect(within(rowOf('Vault')).getByLabelText('Vault')).toBeInTheDocument();
  });

  it('restores an item and says where it is now', async () => {
    // Arrange
    const user = userEvent.setup();
    open();
    await screen.findByRole('row', { name: 'report.pdf' });

    // Act
    await user.click(screen.getByRole('button', { name: 'Restore report.pdf' }));

    // Assert
    expect(await screen.findByText('"report.pdf" is back to the folder "Restored".')).toBeVisible();
    expect(screen.getByRole('link', { name: 'Open' })).toHaveAttribute(
      'href',
      '/folders/folder-restored',
    );
    expect(screen.queryByRole('row', { name: 'report.pdf' })).toBeNull();
  });

  it('keeps an item the server cannot restore and says why', async () => {
    // Arrange
    const user = userEvent.setup();
    open();
    await screen.findByRole('row', { name: 'Vault' });

    // Act
    await user.click(screen.getByRole('button', { name: 'Restore Vault' }));

    // Assert
    expect(await within(rowOf('Vault')).findByRole('alert')).toHaveTextContent(
      'Not enough free storage to restore it.',
    );
  });

  it('deletes an item forever only after the second click', async () => {
    // Arrange
    const user = userEvent.setup();
    open();
    await screen.findByRole('row', { name: 'report.pdf' });
    await user.click(screen.getByRole('button', { name: 'Delete report.pdf forever' }));
    const afterFirst = calls('DELETE').length;

    // Act
    await user.click(screen.getByRole('button', { name: 'Delete for good' }));

    // Assert
    expect(afterFirst).toBe(0);
    await waitFor(() => expect(screen.queryByRole('row', { name: 'report.pdf' })).toBeNull());
    expect(calls('DELETE').map((r) => r.path)).toEqual(['/api/v1/trash-items/id-report.pdf']);
  });

  it('empties the trash after a confirmation and reports the count', async () => {
    // Arrange
    const user = userEvent.setup();
    open();
    await screen.findByRole('row', { name: 'report.pdf' });
    await user.click(screen.getByRole('button', { name: 'Empty trash' }));

    // Act
    const confirm = screen.getByRole('group', { name: 'Confirm emptying the trash' });
    await user.click(within(confirm).getByRole('button', { name: 'Empty trash' }));

    // Assert
    expect(await screen.findByText('2 items deleted for good.')).toBeVisible();
    expect(screen.getByText('The trash is empty')).toBeVisible();
  });
});

describe('deleting the vault forever (AZ-4700)', () => {
  it('says that the vault files cannot be recovered before the second click', async () => {
    // Arrange
    const user = userEvent.setup();
    open();
    await screen.findByRole('row', { name: 'Vault' });

    // Act
    await user.click(screen.getByRole('button', { name: 'Delete Vault forever' }));

    // Assert
    const confirm = screen.getByRole('group', { name: 'Confirm deleting Vault for good' });
    expect(within(confirm).getByText('Its files cannot be recovered.')).toBeVisible();
    expect(calls('DELETE')).toHaveLength(0);
  });
});
