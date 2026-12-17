import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { problem } from '../../../tests/support/http';
import { TreeServer, type Node } from '../../../tests/support/treeServer';
import { api } from '$lib/api';
import { folderStore } from '$lib/files';
import { FolderPeople, peopleText, type Member } from './folderPeople';
import MoveDialog from './MoveDialog.svelte';

let server: TreeServer;
/** `Team` is shared, with `Plans` in it; `Private` is not. */
let team: Node;
let plans: Node;
let secret: Node;

beforeEach(() => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  team = server.add(server.root, { name: 'Team', kind: 'folder' });
  plans = server.add(team, { name: 'Plans', kind: 'folder' });
  secret = server.add(server.root, { name: 'Private', kind: 'folder' });
  server.members.set(team.node_id, [{ name: 'Kim', role: 'viewer' }]);
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

/** Opens the dialog for a file that lies in `folder`. */
async function openIn(folder: Node) {
  const file = server.add(folder, { name: 'a.txt', kind: 'file' });
  await folderStore.open(folder.node_id);
  await waitFor(() => expect(folderStore.trail[0]?.parent_id).toBeNull());
  render(MoveDialog, { nodes: [file], onclose: () => {} });
  return within(screen.getByRole('dialog', { name: 'Move a.txt' }));
}
type Dialog = Awaited<ReturnType<typeof openIn>>;

async function go(dialog: Dialog, ...steps: string[]) {
  for (const name of steps) await userEvent.click(await dialog.findByRole('button', { name }));
  await waitFor(() => expect(dialog.queryByLabelText('Loading the folders')).toBeNull());
}
const warning = (dialog: Dialog) =>
  dialog.queryByText(/What you move here will be open to/)?.textContent?.replace(/\s+/g, ' ');

describe('moving an own item into a shared folder (AC-2)', () => {
  it('says who will see it, with everybody on the way down and the stronger access', async () => {
    // Arrange
    server.members.set(plans.node_id, [
      { name: 'Ada', role: 'viewer' },
      { name: 'Kim', role: 'editor' },
    ]);
    const dialog = await openIn(secret);
    const inPrivate = warning(dialog);

    // Act
    await go(dialog, 'Files', 'Team');
    const inTeam = warning(dialog);
    await go(dialog, 'Plans');

    // Assert
    expect(inPrivate).toBeUndefined();
    expect(inTeam).toContain('open to: Kim (can view).');
    expect(warning(dialog)).toContain('open to: Kim (can edit), Ada (can view).');
  });

  it('names only people who get more access than they have now', async () => {
    // Arrange
    server.members.set(secret.node_id, [
      { name: 'Kim', role: 'viewer' },
      { name: 'Ada', role: 'viewer' },
    ]);
    server.members.set(team.node_id, [
      { name: 'Kim', role: 'viewer' },
      { name: 'Ada', role: 'editor' },
    ]);
    const dialog = await openIn(secret);

    // Act
    await go(dialog, 'Files', 'Team');

    // Assert
    expect(warning(dialog)).toContain('open to: Ada (can edit).');
  });

  it('keeps the move button off until it is known who will see the item', async () => {
    // Arrange
    let answer: () => void = () => {};
    const asked = new Promise<void>((resolve) => (answer = resolve));
    const dialog = await openIn(secret);
    server.intercept = (_method, path) =>
      path === `/api/v1/nodes/${team.node_id}/members`
        ? asked.then(() =>
            Response.json({
              items: [{ member_id: 'k', name: 'Kim', role: 'viewer', created_at: '' }],
            }),
          )
        : undefined;

    // Act
    await userEvent.click(await dialog.findByRole('button', { name: 'Files' }));
    await userEvent.click(await dialog.findByRole('button', { name: 'Team' }));
    await waitFor(() =>
      expect(server.requests.at(-1)?.path).toBe(`/api/v1/nodes/${team.node_id}/members`),
    );
    const early = dialog.getByRole('button', { name: 'Move here' }).hasAttribute('disabled');
    answer();

    // Assert
    expect(early).toBe(true);
    await waitFor(() => expect(warning(dialog)).toContain('Kim (can view)'));
    expect(dialog.getByRole('button', { name: 'Move here' })).toBeEnabled();
  });

  it('says that it could not be checked, and asks again the next time', async () => {
    // Arrange
    const dialog = await openIn(secret);
    server.intercept = (_method, path) =>
      path.endsWith('/members') ? problem(500, 'internal') : undefined;

    // Act
    await go(dialog, 'Files', 'Team');
    const unknown = dialog.queryByText('It could not be checked who else can see this folder.');
    server.intercept = null;
    await go(dialog, 'Plans');

    // Assert
    expect(unknown).not.toBeNull();
    expect(dialog.getByRole('button', { name: 'Move here' })).toBeEnabled();
    expect(warning(dialog)).toContain('Kim (can view)');
  });

  it('asks nobody on the vault page, where nothing can be shared', async () => {
    // Arrange: the picker starts at the folder of the vault, not at the top.
    const file = server.add(secret, { name: 'a.txt', kind: 'file' });
    await folderStore.open(secret.node_id);

    // Act
    render(MoveDialog, {
      nodes: [file],
      start: [secret],
      prepare: async () => {},
      onclose: () => {},
    });
    await screen.findByText('This folder has no folders inside.');

    // Assert
    expect(screen.queryByText(/who else can see this folder/)).toBeNull();
    expect(server.requests.filter(({ path }) => path.endsWith('/members'))).toEqual([]);
  });

  it('does not name people from a path whose top is not known', async () => {
    // Arrange: somebody could reach the folder from above the first known one
    const people = new FolderPeople(api);

    // Act
    const found = await people.gaining([server.root, secret], [team, plans]);

    // Assert
    expect(found).toBeNull();
  });

  it('counts the people after the fifth name', () => {
    // Arrange
    const people = ['A', 'B', 'C', 'D', 'E', 'F', 'G'].map((name): Member => ({
      member_id: name,
      name,
      joined_at: null,
      role: 'viewer',
      created_at: '',
    }));

    // Act
    const text = peopleText(people);

    // Assert
    expect(text).toMatch(/^A \(can view\), .*E \(can view\) and 2 more$/);
  });
});
