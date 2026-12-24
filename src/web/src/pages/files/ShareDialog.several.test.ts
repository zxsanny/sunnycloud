import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, problem } from '../../../tests/support/http';
import { makeNode } from '../../../tests/support/treeServer';
import { api, type NodeView } from '$lib/api';
import ShareDialog from './ShareDialog.svelte';

const NODES = ['Trips', 'Bills', 'Work'].map((name) => makeNode({ name, kind: 'folder' }));
const MIA = { id: '0190aaaa-0000-7000-8000-0000000000c1', name: 'Mia', joined_at: null };

/** Keeps who has which access to which item; `refuse` names the items that take no change. */
function serve(start: Record<string, string>, refuse: string[] = []) {
  const access = new Map(Object.entries(start));
  const sent: string[] = [];
  vi.stubGlobal('fetch', async (request: Request) => {
    const path = new URL(request.url).pathname;
    if (path === '/api/v1/people') return json({ items: [MIA] });
    const [, id, member] = /^\/api\/v1\/nodes\/([^/]+)\/members(\/.+)?$/.exec(path) ?? [];
    const name = NODES.find((node) => node.node_id === id)?.name;
    if (name === undefined) throw new Error(`unplanned request: ${request.method} ${path}`);
    if (member === undefined) {
      const role = access.get(name);
      const held = { member_id: MIA.id, name: MIA.name, joined_at: null, role };
      return json({ items: role ? [{ ...held, created_at: '2026-12-17T10:00:00Z' }] : [] });
    }
    sent.push(`${request.method} ${name}`);
    if (refuse.includes(name)) return problem(503, 'unavailable');
    if (request.method === 'DELETE') {
      access.delete(name);
      return new Response(null, { status: 204 });
    }
    access.set(name, ((await request.json()) as { role: string }).role);
    return json({ emailed: null });
  });
  return { access, sent };
}

async function openDialog() {
  render(ShareDialog, { nodes: NODES as NodeView[], onclose: () => {} });
  const dialog = await screen.findByRole('dialog', { name: 'Share 3 items' });
  return { user: userEvent.setup(), dialog: within(dialog) };
}

beforeEach(() => api.setErrorHandler(() => {}));
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('sharing several items in one step (AZ-4762 AC-4)', () => {
  it('gives the person the same access to every item', async () => {
    // Arrange
    const { access } = serve({});
    const { user, dialog } = await openDialog();

    // Act
    await user.selectOptions(dialog.getByLabelText('Access'), 'Can edit');
    await user.click(await dialog.findByRole('button', { name: 'Share with Mia' }));

    // Assert
    expect(await dialog.findByLabelText('Access of Mia')).toHaveDisplayValue('Can edit');
    expect(Object.fromEntries(access)).toEqual({
      Trips: 'editor',
      Bills: 'editor',
      Work: 'editor',
    });
    expect(dialog.queryByRole('button', { name: 'Share with Mia' })).toBeNull();
    expect(
      dialog.getByText('Links are made for one file or folder at a time.'),
    ).toBeInTheDocument();
  });

  it('shows who has only some of the items, with different access, and can complete it', async () => {
    // Arrange
    const { access } = serve({ Trips: 'viewer', Bills: 'editor' });
    const { user, dialog } = await openDialog();

    // Act
    const select = await dialog.findByLabelText('Access of Mia');
    const before = (select as HTMLSelectElement).selectedOptions[0]?.textContent;
    const partly = dialog.queryByText('2 of 3 items');
    await user.click(await dialog.findByRole('button', { name: 'Share with Mia' }));

    // Assert
    expect(before).toBe('Different access');
    expect(partly).not.toBeNull();
    await vi.waitFor(() => expect(access.get('Work')).toBe('viewer'));
    await vi.waitFor(() => expect(dialog.queryByText('2 of 3 items')).toBeNull());
    expect(new Set(access.values())).toEqual(new Set(['viewer']));
  });

  it('names the items that were refused and shows what is true now', async () => {
    // Arrange
    serve({}, ['Bills']);
    const { user, dialog } = await openDialog();

    // Act
    await user.click(await dialog.findByRole('button', { name: 'Share with Mia' }));

    // Assert
    expect(await dialog.findByText('Not saved for Bills. Try again.')).toBeVisible();
    expect(await dialog.findByText('2 of 3 items')).toBeVisible();
  });

  it('takes the access away only where the person has it', async () => {
    // Arrange
    const { access, sent } = serve({ Trips: 'viewer', Work: 'viewer' });
    const { user, dialog } = await openDialog();

    // Act
    await user.click(await dialog.findByRole('button', { name: /^(Remove|Stop).*Mia/ }));

    // Assert
    expect(await dialog.findByText('Only you.')).toBeVisible();
    expect(access.size).toBe(0);
    expect(sent.sort()).toEqual(['DELETE Trips', 'DELETE Work']);
  });
});
