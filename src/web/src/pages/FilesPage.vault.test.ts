import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json } from '../../tests/support/http';
import { TreeServer, type Node } from '../../tests/support/treeServer';
import { App } from '../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate, route, startRouter } from '$lib/router';
import { session } from '$lib/session';

let server: TreeServer;
let stopRouter: () => void;
let vaultFolder: Node;

beforeEach(() => {
  server = new TreeServer();
  vaultFolder = server.add(server.root, { name: 'Vault', kind: 'folder', vault: true });
  server.add(server.root, { name: 'Docs', kind: 'folder' });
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

async function openFiles() {
  navigate('/', { replace: true });
  render(App);
  await screen.findByText('Docs');
}
const rowOf = (name: string) => screen.getByText(name).closest('tr') as HTMLElement;
const deletes = () => server.requests.filter((r) => r.method === 'DELETE');

describe('the vault on the Files page (AZ-4700)', () => {
  it('shows the vault as a vault that opens on its own page', async () => {
    // Arrange
    const user = userEvent.setup();
    await openFiles();

    // Act
    await user.click(screen.getByRole('button', { name: 'Actions for Vault' }));
    const menu = screen.getByRole('menu', { name: 'Actions for Vault' });
    const items = within(menu)
      .getAllByRole('menuitem')
      .map((item) => item.textContent?.trim());
    await user.click(within(menu).getByRole('menuitem', { name: 'Open vault' }));

    // Assert
    expect(items).toEqual(['Open vault', 'Share…', 'Delete']);
    expect(route.path).toBe(`/vaults/${vaultFolder.node_id}`);
  });

  it('shares the vault with the warning that people open it with the passphrase (AZ-4713)', async () => {
    // Arrange
    const user = userEvent.setup();
    // The dialog looks people up as it opens; nobody else has an account here.
    server.intercept = (method, path) =>
      method === 'GET' && path === '/api/v1/people' ? json({ items: [] }) : undefined;
    await openFiles();
    await user.click(screen.getByRole('button', { name: 'Actions for Vault' }));

    // Act
    await user.click(screen.getByRole('menuitem', { name: 'Share…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Share Vault' });

    // Assert
    expect(
      within(dialog).getByText(
        /open it with its passphrase, which you tell them, and can keep what they open/,
      ),
    ).toBeVisible();
    expect(
      within(dialog).getByText('A vault has no links: only people you add can open it.'),
    ).toBeVisible();
  });

  it('marks the row and its line', async () => {
    // Arrange
    await openFiles();

    // Act
    const row = rowOf('Vault');

    // Assert
    expect(within(row).getByText('Encrypted. Opens on the Vaults page')).toBeVisible();
    expect(within(row).getByLabelText('Vault')).toBeInTheDocument();
  });

  it('deletes the vault only after the person ticks that they understand', async () => {
    // Arrange
    const user = userEvent.setup();
    await openFiles();
    await user.click(screen.getByRole('button', { name: 'Actions for Vault' }));
    await user.click(screen.getByRole('menuitem', { name: 'Delete' }));
    const warning = screen.getByRole('group', { name: 'Confirm deleting the vault' });
    const button = within(warning).getByRole('button', { name: 'Delete vault' });
    const disabledFirst = (button as HTMLButtonElement).disabled;

    // Act
    await user.click(within(warning).getByRole('checkbox'));
    await user.click(button);

    // Assert
    expect(disabledFirst).toBe(true);
    await waitFor(() => expect(deletes()).toHaveLength(1));
    expect(deletes()[0]?.path).toBe(`/api/v1/nodes/${vaultFolder.node_id}`);
  });
});
