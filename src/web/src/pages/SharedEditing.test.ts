import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer, makeNode, type Node } from '../../tests/support/treeServer';
import { App } from '../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';
import { receivedShares } from '$lib/shares';
import { transfer } from '$lib/transfer';

const REVISION = '0190aaaa-0000-7000-8000-00000000f002';
const NEXT = '0190aaaa-0000-7000-8000-00000000f004';

let server: TreeServer;
let stopRouter: () => void;
/** The folder `Holiday` that Kim Lee shares for editing, with two folders and a text. */
let holiday: Node;
let day1: Node;
let day2: Node;
let plan: Node;
let share: string;
let user: ReturnType<typeof userEvent.setup>;

beforeEach(() => {
  server = new TreeServer();
  server.intercept = (_method, path) =>
    path.startsWith('/api/v1/received-shares/') && path.endsWith(`/revisions/${REVISION}/content`)
      ? new Response(new TextEncoder().encode('text'), { status: 206 })
      : undefined;
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  session.status = 'idle';
  session.account = null;
  folderStore.thumbs = {};
  receivedShares.items = [];
  localStorage.clear();
  viewPreference.mode = 'list';
  stopRouter = startRouter();
  user = userEvent.setup();
  holiday = makeNode({ name: 'Holiday', kind: 'folder', parent_id: 'not-for-the-member' });
  share = server.share(holiday, 'editor');
  day1 = server.add(holiday, { name: 'Day 1', kind: 'folder' });
  day2 = server.add(holiday, { name: 'Day 2', kind: 'folder' });
  plan = server.add(holiday, textFile('plan.txt'));
});
afterEach(() => {
  stopRouter();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  transfer.jobs = [];
});

function textFile(name: string) {
  return {
    name,
    kind: 'file' as const,
    media_type: null,
    size: 4,
    current_revision: REVISION,
  };
}

async function openHoliday() {
  navigate(`/shared/${share}/${holiday.node_id}`, { replace: true });
  render(App);
  await screen.findByRole('button', { name: 'New folder' });
  await screen.findByTitle('plan.txt');
}

async function choose(row: string, action: string) {
  await user.click(screen.getByRole('button', { name: `Actions for ${row}` }));
  await user.click(screen.getByRole('menuitem', { name: action }));
}

/** The requests that change something: method and path below the share; any other path stays whole. */
const changes = () =>
  server.requests
    .filter((r) => r.method !== 'GET')
    .map((r) => [r.method, r.path.replace(`/api/v1/received-shares/${share}`, ''), r.body]);
const names = () => folderStore.items.map((item) => item.name);

const saved = (conflictCopy = false, nodeId = '') =>
  vi.spyOn(transfer, 'saveFile').mockResolvedValue({
    ok: true,
    value: { nodeId, revisionId: NEXT, conflictCopy },
  });

describe('editing below a shared folder (AC-1)', () => {
  it('offers an editor what the own files have, but no sharing', async () => {
    // Arrange
    await openHoliday();

    // Act
    const menus: string[][] = [];
    for (const name of ['Day 1', 'plan.txt']) {
      await user.click(screen.getByRole('button', { name: `Actions for ${name}` }));
      menus.push(screen.getAllByRole('menuitem').map((item) => item.textContent?.trim() ?? ''));
      await user.keyboard('{Escape}');
    }

    // Assert
    expect(menus).toEqual([
      ['Open', 'Download', 'Rename…', 'Move to…', 'Delete'],
      ['Open', 'Download', 'Rename…', 'Move to…', 'Delete'],
    ]);
    expect(screen.getByRole('button', { name: 'Upload files' })).toBeEnabled();
    expect(screen.getByRole('button', { name: 'Upload folder' })).toBeEnabled();
    await user.click(screen.getByRole('row', { name: 'plan.txt' }));
    expect(screen.getByRole('toolbar', { name: 'Selected items' })).toHaveTextContent(
      '1 item selected',
    );
  });

  it('offers nothing that changes the shared item itself, only leaving it', async () => {
    // Arrange
    navigate('/shared', { replace: true });
    render(App);
    await screen.findByTitle('Holiday');

    // Act
    await user.click(screen.getByRole('button', { name: 'Actions for Holiday' }));

    // Assert
    expect(screen.getAllByRole('menuitem').map((item) => item.textContent?.trim())).toEqual([
      'Open',
      'Download',
      'Leave',
    ]);
  });

  it('makes a folder, renames and deletes through the share', async () => {
    // Arrange
    await openHoliday();

    // Act
    await user.click(screen.getByRole('button', { name: 'New folder' }));
    await user.type(screen.getByLabelText('Folder name'), 'Day 3');
    await user.click(screen.getByRole('button', { name: 'Create' }));
    await screen.findByTitle('Day 3');
    await choose('plan.txt', 'Rename…');
    const dialog = screen.getByRole('dialog', { name: 'Rename plan.txt' });
    await user.clear(within(dialog).getByLabelText('New name'));
    await user.type(within(dialog).getByLabelText('New name'), 'a plan.txt');
    await user.click(within(dialog).getByRole('button', { name: 'Rename' }));
    await screen.findByTitle('a plan.txt');
    await choose('Day 2', 'Delete');
    const question = screen.getByRole('group', { name: 'Confirm delete' });
    await user.click(within(question).getByRole('button', { name: 'Delete' }));

    // Assert
    await waitFor(() => expect(names()).toEqual(['a plan.txt', 'Day 1', 'Day 3']));
    expect(changes()).toEqual([
      ['POST', '/nodes', { parent_id: holiday.node_id, name: 'Day 3' }],
      ['PATCH', `/nodes/${plan.node_id}`, { name: 'a plan.txt' }],
      ['DELETE', `/nodes/${day2.node_id}`, undefined],
    ]);
  });

  it('moves only within the share: the picker starts at the shared folder and asks for nothing above it', async () => {
    // Arrange
    await openHoliday();

    // Act
    await choose('plan.txt', 'Move to…');
    const dialog = screen.getByRole('dialog', { name: 'Move plan.txt' });
    await user.click(await within(dialog).findByRole('button', { name: 'Day 1' }));
    const path = within(dialog).getByRole('navigation', { name: 'Move to folder' }).textContent;
    await waitFor(() =>
      expect(within(dialog).getByRole('button', { name: 'Move here' })).toBeEnabled(),
    );
    await user.click(within(dialog).getByRole('button', { name: 'Move here' }));

    // Assert
    await waitFor(() => expect(names()).toEqual(['Day 1', 'Day 2']));
    expect(path?.replace(/\s+/g, ' ').trim()).toBe('Holiday Day 1');
    expect(changes()).toEqual([['PATCH', `/nodes/${plan.node_id}`, { parent_id: day1.node_id }]]);
    expect(
      server.requests.filter((r) => r.path.startsWith('/api/v1/nodes')).map((r) => r.path),
    ).toEqual([]);
  });

  it('uploads dropped files into the open folder of the share', async () => {
    // Arrange
    const upload = vi.spyOn(transfer, 'enqueueUpload').mockResolvedValue({ ok: true, value: [] });
    await openHoliday();
    const file = new File(['x'], 'x.txt');

    // Act
    await fireEvent.drop(screen.getByRole('region', { name: 'Shared folder' }), {
      dataTransfer: { items: [{ kind: 'file', getAsFile: () => file }] },
    });

    // Assert
    await waitFor(() =>
      expect(upload).toHaveBeenCalledExactlyOnceWith([{ file }], holiday.node_id, [], share),
    );
  });

  it('sends dropped files where they were dropped, also when another folder is open after reading them', async () => {
    // Arrange: a dropped folder that takes a while to read
    const upload = vi.spyOn(transfer, 'enqueueUpload').mockResolvedValue({ ok: true, value: [] });
    navigate('/', { replace: true });
    render(App);
    await screen.findByText('This folder is empty');
    let read: () => void = () => {};
    const file = new File(['private'], 'private.txt');
    const entry = {
      isDirectory: true,
      fullPath: '/Trip',
      createReader: () => ({
        readEntries: (done: (entries: object[]) => void) => (read = () => done([])),
      }),
    };

    // Act
    await fireEvent.drop(screen.getByRole('region', { name: 'Files' }), {
      dataTransfer: {
        items: [
          { kind: 'file', getAsFile: () => file },
          { kind: 'file', getAsFile: () => file, webkitGetAsEntry: () => entry },
        ],
      },
    });
    navigate(`/shared/${share}/${holiday.node_id}`);
    await screen.findByTitle('plan.txt');
    read();

    // Assert
    await waitFor(() =>
      expect(upload).toHaveBeenCalledExactlyOnceWith(
        [{ file }],
        server.root.node_id,
        ['Trip'],
        null,
      ),
    );
  });

  it('opens a text, saves it through the share and keeps the share when another folder is opened', async () => {
    // Arrange
    const save = saved();
    await openHoliday();
    await user.dblClick(screen.getByRole('row', { name: 'plan.txt' }));
    await user.type(await screen.findByRole('textbox'), '!');

    // Act
    await folderStore.open(null);
    await user.click(screen.getByRole('button', { name: 'Save' }));

    // Assert
    await screen.findByText('No unsaved changes');
    expect(save.mock.calls[0]?.[1]).toEqual({
      shareId: share,
      parentId: holiday.node_id,
      name: 'plan.txt',
      baseRevision: REVISION,
    });
  });

  it.each(['Rename…', 'Move to…'])(
    'closes the dialog of "%s" when the share ends',
    async (action) => {
      // Arrange
      await openHoliday();
      await choose('plan.txt', action);
      const open = screen.queryByRole('dialog') !== null;

      // Act
      folderStore.end('share');

      // Assert
      expect(open).toBe(true);
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    },
  );

  it('takes the controls away when the server says that the person may only view now', async () => {
    // Arrange
    await openHoliday();
    const held = server.shares.get(share);
    if (held) held.role = 'viewer';

    // Act
    await choose('Day 2', 'Delete');
    await user.click(screen.getByRole('button', { name: 'Delete' }));

    // Assert
    expect(await screen.findByText('You cannot delete this item.')).toBeInTheDocument();
    expect(await screen.findByText(/Shared by Kim Lee · Can view/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'New folder' })).toBeNull();
    expect(names()).toContain('Day 2');
  });
});

describe('a text file that was shared on its own', () => {
  async function editNote() {
    const note = makeNode({ ...textFile('note.txt'), parent_id: 'not-for-the-member' });
    const noteShare = server.share(note, 'editor');
    navigate('/shared', { replace: true });
    render(App);
    await user.click(await screen.findByRole('button', { name: 'note.txt' }));
    await user.type(await screen.findByRole('textbox'), '!');
    return { note, noteShare };
  }

  it('is saved by naming the file itself, and the list is read again', async () => {
    // Arrange
    const save = saved();
    const { note, noteShare } = await editNote();
    const lists = () => server.requests.filter((r) => r.path === '/api/v1/received-shares').length;
    const before = lists();

    // Act
    await user.click(screen.getByRole('button', { name: 'Save' }));

    // Assert
    await waitFor(() => expect(lists()).toBe(before + 1));
    expect(save.mock.calls[0]?.[1]).toMatchObject({ shareId: noteShare, parentId: note.node_id });
  });

  it('says that a conflict copy lies where the person cannot see it', async () => {
    // Arrange
    const { note } = await editNote();
    saved(true, note.node_id);

    // Act
    await user.click(screen.getByRole('button', { name: 'Save' }));

    // Assert
    expect(
      await screen.findByText(/in the folder of its owner, where you cannot see it\.$/),
    ).toBeInTheDocument();
    await screen.findByText('No unsaved changes');
    expect(
      server.requests.map((r) => r.path).filter((path) => path.startsWith('/api/v1/nodes')),
    ).toEqual([]);
  });
});
