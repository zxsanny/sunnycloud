import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, problem } from '../../../tests/support/http';
import { makeNode, TreeServer } from '../../../tests/support/treeServer';
import { receivedShares } from '$lib/shares';
import RowHarness from './fixtures/RowHarness.svelte';
import { rowDialog } from './rowDialog.svelte';
import VersionsDialog from './VersionsDialog.svelte';

const FILE = makeNode({ name: 'plan.txt', kind: 'file' });
const version = (id: string, at: string, keptUntil: string | null = '2027-01-20T10:00:00Z') => ({
  revision_id: id,
  size: 2048,
  created_at: at,
  kept_until: keptUntil,
  author: null,
});
const NEW = version('new', '2026-12-22T10:00:00Z');
const OLD = version('old', '2026-12-20T10:00:00Z');

let server: TreeServer;
/** The revision that is the current one. */
let current: typeof NEW;
let restoring: () => Response;

beforeEach(() => {
  server = new TreeServer();
  current = NEW;
  restoring = () => {
    current = OLD;
    return new Response(null, { status: 204 });
  };
  server.intercept = (method, path) => {
    if (method === 'POST' && path.endsWith(`/versions/old/restorations`)) return restoring();
    if (!path.endsWith('/versions')) return undefined;
    const earlier = [NEW, OLD].filter((item) => item !== current);
    return json({ current: { ...current, kept_until: null }, earlier, next: null });
  };
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
});
afterEach(() => {
  vi.unstubAllGlobals();
  rowDialog.current = null;
  receivedShares.items = [];
});

const restoreOld = () => screen.findByRole('button', { name: /^Restore the version of 20 Dec/ });

describe('the version history of a file', () => {
  it('brings an earlier version back and then offers the one it replaced', async () => {
    // Arrange
    const user = userEvent.setup();
    render(RowHarness, { node: FILE });
    await user.click(screen.getByRole('button', { name: 'Actions for plan.txt' }));
    await user.click(screen.getByRole('menuitem', { name: 'Version history…' }));

    // Act
    await user.click(await restoreOld());

    // Assert
    expect(await screen.findByText(/The version of 20 Dec 2026.* is back/)).toBeVisible();
    expect(screen.getByRole('button', { name: /^Restore the version of 22 Dec/ })).toBeVisible();
    expect(screen.queryByRole('button', { name: /^Restore the version of 20 Dec/ })).toBeNull();
  });

  it('says why a file that somebody edits is not changed, and still offers the download', async () => {
    // Arrange
    const user = userEvent.setup();
    restoring = () => problem(409, 'file_in_use');
    render(VersionsDialog, { node: FILE, shareId: 'share-1', onclose: () => {} });

    // Act
    await user.click(await restoreOld());

    // Assert
    expect(await screen.findByText(/open for editing/)).toBeVisible();
    const link = screen.getByRole('link', { name: /^Download the version of 20 Dec/ });
    await waitFor(() =>
      expect(link).toHaveAttribute(
        'href',
        `/api/v1/received-shares/share-1/nodes/${FILE.node_id}/versions/old/content`,
      ),
    );
  });

  it('is not offered for a folder', async () => {
    // Arrange
    const user = userEvent.setup();
    const folder = render(RowHarness, { node: makeNode({ name: 'Docs', kind: 'folder' }) });

    // Act
    await user.click(screen.getByRole('button', { name: 'Actions for Docs' }));

    // Assert
    expect(screen.queryByRole('menuitem', { name: 'Version history…' })).toBeNull();
    folder.unmount();
  });
});
