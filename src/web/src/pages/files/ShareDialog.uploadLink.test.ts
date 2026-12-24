import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, stubServer, type Reply } from '../../../tests/support/http';
import { makeNode } from '../../../tests/support/treeServer';
import { api } from '$lib/api';
import RowHarness from './fixtures/RowHarness.svelte';

const FOLDER = makeNode({ name: 'Wedding', kind: 'folder' });
const LINK = '0190aaaa-0000-7000-8000-0000000000e1';
const URL_PATH = '/s/sc_shr_Q7mVb4LpT8wZr1NcY6dHs3EjA5uG0oRkWiPqXe9fK2x';
const item = {
  id: LINK,
  node_id: FOLDER.node_id,
  expires_at: '2099-12-31T10:00:00Z',
  has_password: false,
  created_at: '2026-12-24T09:00:00Z',
  upload: { limit: 50_000_000_000, received_bytes: 1_200_000_000, received_files: 3 },
};

async function openDialog(extra: Record<string, Reply>) {
  const server = stubServer({
    'GET /api/v1/shares': json({ items: [] }),
    'GET /api/v1/server-info': json({ api_versions: ['v1'], block_size: 2_097_152 }),
    'GET /api/v1/people': json({ items: [] }),
    [`GET /api/v1/nodes/${FOLDER.node_id}/members`]: json({ items: [] }),
    ...extra,
  });
  const user = userEvent.setup();
  render(RowHarness, { node: FOLDER });
  await user.click(screen.getByRole('button', { name: 'Actions for Wedding' }));
  await user.click(screen.getByRole('menuitem', { name: 'Share…' }));
  const dialog = within(await screen.findByRole('dialog', { name: 'Share Wedding' }));
  return { server, user, dialog };
}

beforeEach(() => api.setErrorHandler(() => {}));
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('the share dialog of a folder', () => {
  it('makes a link that takes files up to the chosen total, after saying what that means', async () => {
    // Arrange
    const { server, user, dialog } = await openDialog({
      'POST /api/v1/shares': json(
        { ...item, token: 'x', url_path: URL_PATH, upload: undefined },
        201,
      ),
    });
    const warned = await dialog.findByText(/not checked for viruses, and they sync to your/);
    const named = dialog.getByText(/They see the folder's name/);

    // Act
    await user.selectOptions(dialog.getByLabelText('Takes in total'), '50 GB');
    await user.click(dialog.getByRole('button', { name: 'Create link' }));

    // Assert
    expect(await dialog.findByText(`${location.origin}${URL_PATH}`)).toBeVisible();
    expect(warned).toBeDefined();
    expect(named).toBeDefined();
    expect(server.calls.find((call) => call.method === 'POST')?.body).toEqual({
      node_id: FOLDER.node_id,
      upload_limit: 50_000_000_000,
    });
  });

  it('lists what each link took in, and revokes one', async () => {
    // Arrange
    const { server, user, dialog } = await openDialog({
      'GET /api/v1/shares': json({ items: [item] }),
      [`DELETE /api/v1/shares/${LINK}`]: new Response(null, { status: 204 }),
    });
    const line = await dialog.findByText('Received 3 files, 1.2 GB of 50.0 GB');

    // Act
    await user.click(dialog.getByRole('button', { name: /Revoke link created/ }));
    const question = dialog.getByText(/can send nothing more. What arrived stays./);
    await user.click(dialog.getByRole('button', { name: 'Revoke link' }));

    // Assert
    expect(await dialog.findByText('This folder has no links yet.')).toBeVisible();
    expect([line, question]).toHaveLength(2);
    expect(server.calls.filter((call) => call.method === 'DELETE')).toHaveLength(1);
  });
});
