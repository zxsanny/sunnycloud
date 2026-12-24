import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, problem, stubServer, type Reply } from '../../../tests/support/http';
import { makeNode } from '../../../tests/support/treeServer';
import { api } from '$lib/api';
import { formatDateTime } from '$lib/format';
import RowHarness from './fixtures/RowHarness.svelte';

const FOLDER = makeNode({ name: 'Trips', kind: 'folder' });
const FILE = makeNode({ name: 'plan.txt', kind: 'file' });
type Known = { id: string; name: string; joined_at: string | null };
const MIA: Known = { id: '0190aaaa-0000-7000-8000-0000000000c1', name: 'Mia', joined_at: null };
const OLE: Known = { id: '0190aaaa-0000-7000-8000-0000000000c2', name: 'Ole', joined_at: null };
const PEOPLE = 'GET /api/v1/people';
const MEMBERS = `GET /api/v1/nodes/${FOLDER.node_id}/members`;
const member = (id: string) => `/api/v1/nodes/${FOLDER.node_id}/members/${id}`;
const none = () => new Response(null, { status: 204 });
/** No mail was due: the item is not a vault. */
const granted = () => json({ emailed: null });

/** A server with two people, which keeps who has access to the folder; only Mia's access can change. */
function serve(extra: Record<string, Reply> = {}, known: Known[] = [MIA, OLE]) {
  const access = new Map<string, string>();
  const server = stubServer({
    'GET /api/v1/shares': json({ items: [] }),
    'GET /api/v1/server-info': json({ api_versions: ['v1'], block_size: 2_097_152 }),
    [PEOPLE]: () => {
      const asked = server.calls.at(-1)?.url.searchParams.get('name') ?? '';
      const named = known.filter((p) => p.name.toLowerCase().includes(asked.toLowerCase()));
      return json({ items: named });
    },
    [MEMBERS]: () =>
      json({
        items: known
          .filter((person) => access.has(person.id))
          .map((person) => ({
            member_id: person.id,
            name: person.name,
            joined_at: person.joined_at,
            role: access.get(person.id),
            created_at: '2026-12-17T10:00:00Z',
          })),
      }),
    [`PUT ${member(MIA.id)}`]: () => {
      const { role } = server.calls.at(-1)?.body as { role: string };
      access.set(MIA.id, role);
      return granted();
    },
    [`DELETE ${member(MIA.id)}`]: () => {
      access.delete(MIA.id);
      return none();
    },
    ...extra,
  });
  return server;
}

async function openDialog(node = FOLDER) {
  const user = userEvent.setup();
  render(RowHarness, { node });
  await user.click(screen.getByRole('button', { name: `Actions for ${node.name}` }));
  await user.click(screen.getByRole('menuitem', { name: 'Share…' }));
  const dialog = await screen.findByRole('dialog', { name: `Share ${node.name}` });
  await within(dialog).findByText('Only you.');
  return { user, dialog };
}

const shareWithMia = (dialog: HTMLElement) =>
  within(dialog).findByRole('button', { name: 'Share with Mia' });

beforeEach(() => api.setErrorHandler(() => {}));
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('the share dialog: people (AZ-4677)', () => {
  it('shares a folder with the picked person as "can edit" and lists them with that access', async () => {
    // Arrange
    const server = serve();
    const { user, dialog } = await openDialog();

    // Act
    await user.selectOptions(within(dialog).getByLabelText('Access'), 'Can edit');
    await user.click(await shareWithMia(dialog));

    // Assert
    expect(await within(dialog).findByLabelText('Access of Mia')).toHaveDisplayValue('Can edit');
    expect(server.calls.find((call) => call.method === 'PUT')?.body).toEqual({ role: 'editor' });
    expect(within(dialog).queryByRole('button', { name: 'Share with Mia' })).toBeNull();
    expect(within(dialog).getByRole('button', { name: 'Share with Ole' })).toBeEnabled();
    expect(within(dialog).queryByText('New link')).toBeNull();
  });

  it.each([
    [true, 'Mia was told by email. Give them the passphrase yourself.'],
    [false, 'Mia could not be told by email. Tell them yourself, and give them the passphrase.'],
  ])('says whether the person was told about a vault by email: %s', async (emailed, text) => {
    // Arrange
    serve({ [`PUT ${member(MIA.id)}`]: () => json({ emailed }) });
    const { user, dialog } = await openDialog();

    // Act
    await user.click(await shareWithMia(dialog));

    // Assert
    expect(await within(dialog).findByText(text)).toBeVisible();
  });

  it('tells two people with one name apart by the day they joined, also once one of them has access', async () => {
    // Arrange
    const early = { ...OLE, name: 'Olena Koval', joined_at: '2026-12-03T10:05:00Z' };
    const late = { ...MIA, name: 'olena koval', joined_at: '2026-12-09T10:05:00Z' };
    const server = serve({}, [early, late, { ...OLE, id: 'ole' }]);
    const { user, dialog } = await openDialog();
    const people = await within(dialog).findByRole('list', { name: 'People to share with' });
    const offered = within(people)
      .getAllByRole('listitem')
      .map((row) => row.textContent?.replace('Share', '').trim());

    // Act
    await user.click(
      within(dialog).getByRole('button', { name: 'Share with olena koval, joined 9 Dec 2026' }),
    );

    // Assert
    const access = await within(dialog).findByRole('list', { name: 'Who has access' });
    expect(offered).toEqual([
      'Olena Koval joined 3 Dec 2026',
      'olena koval joined 9 Dec 2026',
      'Ole',
    ]);
    expect(server.calls.find((call) => call.method === 'PUT')?.url.pathname).toBe(member(late.id));
    expect(within(access).getByText('joined 9 Dec 2026')).toBeVisible();
    expect(
      within(access).getByRole('button', { name: 'Remove olena koval, joined 9 Dec 2026' }),
    ).toBeEnabled();
  });

  it('adds the time when both joined on one day, one of them with access already', async () => {
    // Arrange
    const first = { ...MIA, name: 'Olena', joined_at: '2026-12-03T10:05:00Z' };
    const second = { ...OLE, name: 'Olena', joined_at: '2026-12-03T10:20:00Z' };
    serve({}, [first, second]);
    const { user, dialog } = await openDialog();
    const buttons = await within(dialog).findAllByRole('button', { name: /^Share with Olena/ });

    // Act
    await user.click(buttons[0] as HTMLElement);

    // Assert
    const shown = () =>
      within(dialog)
        .getAllByText(/^joined/)
        .map((text) => text.textContent);
    await within(dialog).findByRole('list', { name: 'Who has access' });
    expect(shown()).toEqual(
      [second, first].map((one) => `joined ${formatDateTime(one.joined_at)}`),
    );
    expect(new Set(shown()).size).toBe(2);
  });

  it('shows the new access after a change, and nobody after the person is removed', async () => {
    // Arrange
    serve();
    const { user, dialog } = await openDialog();
    await user.click(await shareWithMia(dialog));
    const access = await within(dialog).findByLabelText('Access of Mia');
    const before = (access as HTMLSelectElement).value;

    // Act
    await user.selectOptions(access, 'Can edit');
    await waitFor(() => expect(access).toBeEnabled());
    const after = (access as HTMLSelectElement).value;
    await user.click(within(dialog).getByRole('button', { name: 'Remove Mia' }));

    // Assert
    expect([before, after]).toEqual(['viewer', 'editor']);
    expect(await within(dialog).findByText('Only you.')).toBeVisible();
    expect(await shareWithMia(dialog)).toBeEnabled();
  });

  it('shows the access the server holds when the answer to a change was lost', async () => {
    // Arrange: the change is stored, but the connection ends before the answer
    let stored = 'viewer';
    let lost = false;
    const server = serve({
      [`PUT ${member(MIA.id)}`]: () => {
        if (!lost) return granted();
        stored = 'editor';
        throw new TypeError('connection lost');
      },
      [MEMBERS]: () =>
        json({
          items: server.calls.some((call) => call.method === 'PUT')
            ? [
                {
                  member_id: MIA.id,
                  name: 'Mia',
                  joined_at: null,
                  role: stored,
                  created_at: '2026-12-17T10:00:00Z',
                },
              ]
            : [],
        }),
    });
    const { user, dialog } = await openDialog();
    await user.click(await shareWithMia(dialog));
    const access = await within(dialog).findByLabelText('Access of Mia');
    lost = true;

    // Act
    await user.selectOptions(access, 'Can edit');

    // Assert
    expect(await within(dialog).findByRole('alert')).toBeVisible();
    await waitFor(() => expect(access).toBeEnabled());
    expect(access).toHaveDisplayValue('Can edit');
  });

  it('keeps the old access and says so when the server refuses the change', async () => {
    // Arrange
    let refuse = false;
    const server = serve({
      [`PUT ${member(MIA.id)}`]: () => (refuse ? problem(404, 'not_found') : granted()),
      [MEMBERS]: () =>
        json({
          items: server.calls.some((call) => call.method === 'PUT')
            ? [
                {
                  member_id: MIA.id,
                  name: 'Mia',
                  joined_at: null,
                  role: 'viewer',
                  created_at: '2026-12-17T10:00:00Z',
                },
              ]
            : [],
        }),
    });
    const { user, dialog } = await openDialog();
    await user.click(await shareWithMia(dialog));
    const access = await within(dialog).findByLabelText('Access of Mia');
    refuse = true;

    // Act
    await user.selectOptions(access, 'Can edit');

    // Assert
    expect(
      await within(dialog).findByText('This person or this item no longer exists.'),
    ).toBeVisible();
    await waitFor(() => expect(access).toHaveDisplayValue('Can view'));
  });

  it('finds people by the typed name and ignores an answer that comes too late', async () => {
    // Arrange: the answer to the first letter waits until the one to both letters is shown.
    let release: (answer: Response) => void = () => {};
    const late = new Promise<Response>((resolve) => (release = resolve));
    const names = () =>
      server.calls
        .filter((call) => call.url.pathname === '/api/v1/people')
        .map((call) => call.url.searchParams.get('name'));
    const server = serve({
      [PEOPLE]: () =>
        ({ '': json({ items: [MIA, OLE] }), o: late, ol: json({ items: [OLE] }) })[
          names().at(-1) ?? ''
        ] ?? problem(500, 'internal'),
    });
    const { user, dialog } = await openDialog();
    await shareWithMia(dialog);
    const mia = () => within(dialog).queryByRole('button', { name: 'Share with Mia' });

    // Act
    await user.type(within(dialog).getByLabelText('Find a person'), 'ol');
    await waitFor(() => expect(mia()).toBeNull());
    const answer = json({ items: [MIA, OLE] });
    release(answer);
    await waitFor(() => expect(answer.bodyUsed).toBe(true));
    await new Promise((resolve) => setTimeout(resolve));

    // Assert
    expect(names()).toEqual(['', 'o', 'ol']);
    expect(within(dialog).getByRole('button', { name: 'Share with Ole' })).toBeVisible();
    expect(mia()).toBeNull();
  });

  it('says what an editor can do and whose storage is used', async () => {
    // Arrange
    serve();

    // Act
    const { dialog } = await openDialog();

    // Assert
    expect(
      within(dialog).getByText(/can also delete what is in this folder, for good/),
    ).toBeVisible();
    expect(within(dialog).getByText(/is deleted with your account/)).toBeVisible();
  });

  it('offers people and links for a file', async () => {
    // Arrange
    serve({
      [`GET /api/v1/nodes/${FILE.node_id}/members`]: () => json({ items: [] }),
      'GET /api/v1/shares': () => json({ items: [] }),
      'GET /api/v1/server-info': () => problem(503, 'unavailable'),
    });

    // Act
    const { dialog } = await openDialog(FILE);

    // Assert
    expect(await shareWithMia(dialog)).toBeEnabled();
    expect(within(dialog).getByRole('button', { name: 'Create link' })).toBeVisible();
    expect(within(dialog).getByText(/People who can edit can replace the content/)).toBeVisible();
  });
});
