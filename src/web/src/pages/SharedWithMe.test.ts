import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeSocket } from '../../tests/support/fakeSocket';
import { json, problem } from '../../tests/support/http';
import {
  changeBytes,
  helloBytes,
  sharedChangeBytes,
  sharedEndedBytes,
  sharedGoneBytes,
  sharedOpenedBytes,
  sharedThumbBytes,
} from '../../tests/support/realtimeFrames';
import { TreeServer, makeNode, type Node } from '../../tests/support/treeServer';
import { App } from '../app';
import { folderStore, viewPreference } from '$lib/files';
import { notices } from '$lib/notices';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';
import { receivedShares } from '$lib/shares';
import { transfer } from '$lib/transfer';

let server: TreeServer;
let stopRouter: () => void;
/** The shared folder `Holiday` of Kim Lee with a folder, a picture, a text and an archive. */
let holiday: Node;
let day1: Node;
let beach: Node;
let share: string;

beforeEach(() => {
  FakeSocket.reset();
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  session.status = 'idle';
  session.account = null;
  folderStore.thumbs = {};
  receivedShares.items = [];
  receivedShares.status = 'loading';
  notices.items = [];
  localStorage.clear();
  viewPreference.mode = 'list';
  stopRouter = startRouter();
  holiday = makeNode({ name: 'Holiday', kind: 'folder', parent_id: 'not-for-the-member' });
  share = server.share(holiday);
  day1 = server.add(holiday, { name: 'Day 1', kind: 'folder' });
  beach = server.add(holiday, { name: 'beach.jpg', kind: 'file', media_type: 'image/jpeg' });
  server.add(holiday, { name: 'plan.txt', kind: 'file', media_type: null });
});
afterEach(() => {
  stopRouter();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  transfer.jobs = [];
});

function open(path = '/shared') {
  navigate(path, { replace: true });
  return render(App);
}
const openHoliday = () => open(`/shared/${share}/${holiday.node_id}`);

const rowOf = (name: string) => screen.getByTitle(name).closest('tr') as HTMLElement;
const crumbs = () => screen.getByRole('navigation', { name: 'Breadcrumb' });
const listings = () => server.requests.filter((r) => r.path.endsWith('/children')).length;

async function menuOf(name: string): Promise<string[]> {
  await userEvent.click(screen.getByRole('button', { name: `Actions for ${name}` }));
  const items = screen.getAllByRole('menuitem').map((item) => item.textContent?.trim() ?? '');
  await userEvent.keyboard('{Escape}');
  return items;
}

/** The page shows the folder and the server follows it. */
async function goLive() {
  openHoliday();
  await screen.findByTitle('beach.jpg');
  const socket = FakeSocket.last;
  socket.autoPong = true;
  socket.open();
  socket.deliver(helloBytes());
  await waitFor(() => expect(socket.sent.some((frame) => frame[0] === 0x10)).toBe(true));
  const before = listings();
  socket.deliver(sharedOpenedBytes(holiday.node_id));
  await waitFor(() => expect(listings()).toBe(before + 1));
  await waitFor(() => expect(folderStore.status).toBe('ready'));
  return socket;
}

describe('Shared with me: the list and browsing (AC-1)', () => {
  it('lists what is shared, by whom and how, and opens a folder from there', async () => {
    // Arrange
    const report = makeNode({ name: 'report.pdf', kind: 'file', media_type: 'application/pdf' });
    server.share(report, 'editor', 'Ada Byron');
    open();
    await screen.findByTitle('report.pdf');
    const rows = [rowOf('Holiday').textContent, rowOf('report.pdf').textContent];

    // Act
    await userEvent.click(screen.getByRole('link', { name: 'Holiday' }));

    // Assert
    expect(rows[0]).toMatch(/Kim Lee.*Can view/s);
    expect(rows[1]).toMatch(/Ada Byron.*Can edit/s);
    expect(await screen.findByTitle('beach.jpg')).toBeInTheDocument();
    expect(location.pathname).toBe(`/shared/${share}/${holiday.node_id}`);
  });

  it('opens a shared vault on the vault page and can leave it (AZ-4713)', async () => {
    // Arrange
    const safe = makeNode({ name: 'Safe', kind: 'folder', vault: true });
    const vaultShare = server.share(safe, 'editor', 'Ada Byron');
    open();
    await screen.findByTitle('Safe');

    // Act
    const items = await menuOf('Safe');
    const link = screen.getByRole('link', { name: 'Safe' });

    // Assert
    expect(items).toEqual(['Open vault', 'Leave']);
    expect(link.getAttribute('href')).toBe(`/shared/${vaultShare}/vault`);
  });

  it('starts the path at the shared folder and never asks for what is above it', async () => {
    // Arrange
    server.add(day1, { name: 'morning.jpg', kind: 'file', media_type: 'image/jpeg' });
    openHoliday();

    // Act
    await userEvent.dblClick(await screen.findByRole('row', { name: 'Day 1' }));
    await screen.findByTitle('morning.jpg');

    // Assert
    await waitFor(() => expect(crumbs()).toHaveTextContent(/^Shared with me\s*Holiday\s*Day 1$/));
    expect(within(crumbs()).getByRole('link', { name: 'Shared with me' })).toHaveAttribute(
      'href',
      '/shared',
    );
    expect(within(crumbs()).getByRole('link', { name: 'Holiday' })).toHaveAttribute(
      'href',
      `/shared/${share}/${holiday.node_id}`,
    );
    expect(screen.getByText(/Shared by Kim Lee/)).toHaveTextContent('Can view');
    const own = server.requests.filter((r) => r.path.startsWith('/api/v1/nodes/'));
    expect(own).toEqual([]);
  });

  it('selects a row in a folder shared for viewing, with no Move or Delete (AZ-4701 AC-6)', async () => {
    // Arrange
    openHoliday();
    await screen.findByTitle('beach.jpg');

    // Act
    await userEvent.click(screen.getByRole('row', { name: 'beach.jpg' }));

    // Assert
    expect(screen.getByRole('row', { name: 'beach.jpg' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.queryByRole('toolbar', { name: 'Selected items' })).toBeNull();
  });

  it('reads previews, the opened picture and downloads through the share', async () => {
    // Arrange
    const download = vi.spyOn(transfer, 'download').mockResolvedValue({ kind: 'VerifiedSaved' });
    const base = `/api/v1/received-shares/${share}/nodes/${beach.node_id}`;
    openHoliday();
    await screen.findByTitle('beach.jpg');
    const small = rowOf('beach.jpg').querySelector('img')?.getAttribute('src');

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Actions for beach.jpg' }));
    await userEvent.click(screen.getByRole('menuitem', { name: 'Download' }));
    await userEvent.dblClick(screen.getByRole('row', { name: 'beach.jpg' }));

    // Assert
    expect(small).toBe(`${base}/thumbnail?size=small`);
    const viewer = within(screen.getByRole('dialog', { name: 'beach.jpg' }));
    expect(viewer.getByRole('img')).toHaveAttribute('src', `${base}/thumbnail?size=preview`);
    expect(viewer.getByRole('link', { name: 'Download' })).toHaveAttribute(
      'href',
      `${base}/content`,
    );
    expect(download).toHaveBeenCalledWith({ nodeId: beach.node_id, shareId: share });
  });

  it('plays a shared video, and shows a shared file that was shared on its own', async () => {
    // Arrange
    const clip = makeNode({ name: 'clip.mp4', kind: 'file', media_type: 'video/mp4' });
    const id = server.share(clip);
    open();

    // Act
    await userEvent.click(await screen.findByRole('button', { name: 'clip.mp4' }));

    // Assert
    const video = screen.getByRole('dialog', { name: 'clip.mp4' }).querySelector('video');
    expect(video).toHaveAttribute(
      'src',
      `/api/v1/received-shares/${id}/nodes/${clip.node_id}/transcode`,
    );
  });

  it('shows the icon for a preview that is not there yet, and the picture once it is ready', async () => {
    // Arrange
    const socket = await goLive();
    const picture = () => rowOf('beach.jpg').querySelector('img');
    await fireEvent.error(picture() as HTMLImageElement);
    const whileMissing = picture();

    // Act
    socket.deliver(sharedThumbBytes(holiday.node_id, beach.content_hash as string, 2));

    // Assert
    expect(whileMissing).toBeNull();
    await waitFor(() => expect(picture()).not.toBeNull());
  });

  it('says that nothing is shared, and that the list could not be loaded', async () => {
    // Arrange
    server.shares.clear();
    let broken = true;
    server.intercept = (_method, path) =>
      broken && path === '/api/v1/received-shares' ? problem(500, 'internal') : undefined;
    open();
    const failed = await screen.findByText('The list could not be loaded.');

    // Act
    broken = false;
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));

    // Assert
    expect(await screen.findByText('Nothing is shared with you')).toBeInTheDocument();
    expect(failed).not.toBeInTheDocument();
  });
});

describe('Shared with me: what a viewer may do (AC-2)', () => {
  it('offers open, download and leave in the list', async () => {
    // Arrange
    server.share(makeNode({ name: 'clip.mp4', kind: 'file', media_type: 'video/mp4' }));
    server.share(makeNode({ name: 'notes.txt', kind: 'file', media_type: null }));
    open();
    await screen.findByTitle('clip.mp4');

    // Act
    const menus = [await menuOf('Holiday'), await menuOf('clip.mp4'), await menuOf('notes.txt')];

    // Assert: a text has no viewer, so its one action is the download
    expect(menus).toEqual([
      ['Open', 'Download', 'Leave'],
      ['Open', 'Download', 'Leave'],
      ['Download', 'Leave'],
    ]);
  });

  it.each(['list', 'grid'] as const)(
    'offers open and download inside the folder and nothing that changes it (%s)',
    async (mode) => {
      // Arrange
      viewPreference.mode = mode;
      openHoliday();
      await screen.findByTitle('beach.jpg');

      // Act
      const menus = [await menuOf('Day 1'), await menuOf('beach.jpg'), await menuOf('plan.txt')];

      // Assert
      expect(menus).toEqual([['Open', 'Download'], ['Open', 'Download'], ['Download']]);
      expect(screen.queryByRole('checkbox')).toBeNull();
      for (const name of ['New folder', 'Upload files', 'Upload folder'])
        expect(screen.queryByRole('button', { name })).toBeNull();
    },
  );

  it('uploads nothing that is dropped on the folder', async () => {
    // Arrange
    const upload = vi.spyOn(transfer, 'enqueueUpload');
    openHoliday();
    await screen.findByTitle('beach.jpg');

    // Act
    const taken = !(await fireEvent.drop(screen.getByRole('region', { name: 'Shared folder' }), {
      dataTransfer: { items: [{ kind: 'file', getAsFile: () => new File(['x'], 'x.txt') }] },
    }));
    await new Promise((resolve) => setTimeout(resolve, 20));

    // Assert: the drop is taken all the same, so that the browser does not leave the page for the file
    expect(taken).toBe(true);
    expect(upload).not.toHaveBeenCalled();
  });

  it('asks before leaving and takes the item off the list', async () => {
    // Arrange
    open();
    await screen.findByTitle('Holiday');
    await userEvent.click(screen.getByRole('button', { name: 'Actions for Holiday' }));
    await userEvent.click(screen.getByRole('menuitem', { name: 'Leave' }));
    const asked = server.requests.filter((r) => r.method === 'DELETE').length;

    // Act
    await userEvent.click(
      within(screen.getByRole('group', { name: 'Confirm leaving' })).getByRole('button', {
        name: 'Leave',
      }),
    );

    // Assert
    expect(await screen.findByText('Nothing is shared with you')).toBeInTheDocument();
    expect(asked).toBe(0);
    expect(server.shares.size).toBe(0);
  });

  it('keeps the item and says so when leaving fails', async () => {
    // Arrange
    server.intercept = (method) => (method === 'DELETE' ? problem(500, 'internal') : undefined);
    open();
    await screen.findByTitle('Holiday');
    await userEvent.click(screen.getByRole('button', { name: 'Actions for Holiday' }));
    await userEvent.click(screen.getByRole('menuitem', { name: 'Leave' }));

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Leave' }));

    // Assert
    expect(await screen.findByText(/could not leave/)).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Holiday' })).toBeInTheDocument();
  });
});

describe('Shared with me: live updates and the end of a share (AC-3)', () => {
  it('applies what is pushed about the folder and ignores changes of the own account', async () => {
    // Arrange
    const socket = await goLive();
    const own = { seq: 900, parentId: holiday.node_id, name: 'mine.txt' };

    // Act
    socket.deliver(
      sharedChangeBytes(holiday.node_id, {
        seq: 5,
        nodeId: '0190bbbb-0000-7000-8000-0000000000a5',
        name: 'evening.jpg',
      }),
    );
    socket.deliver(sharedGoneBytes(holiday.node_id, beach.node_id, 6));
    socket.deliver(changeBytes({ ...own, nodeId: '0190bbbb-0000-7000-8000-0000000000a6' }));
    socket.deliver(changeBytes({ ...own, nodeId: day1.node_id, parentId: null, deleted: true }));

    // Assert
    expect(await screen.findByTitle('evening.jpg')).toBeInTheDocument();
    expect(folderStore.items.map((item) => item.name)).toEqual([
      'Day 1',
      'evening.jpg',
      'plan.txt',
    ]);
  });

  it('keeps a change that is pushed while the listing is being read again', async () => {
    // Arrange
    const socket = await goLive();
    let answer: (response: Response) => void = () => {};
    const old = json({ items: server.childrenOf(holiday.node_id), next: null });
    server.intercept = (_method, path) =>
      path.endsWith('/children') ? new Promise((resolve) => (answer = resolve)) : undefined;
    const before = listings();
    socket.deliver(sharedOpenedBytes(holiday.node_id));
    await waitFor(() => expect(listings()).toBe(before + 1));

    // Act: the answer was read before the rename that the frame tells
    socket.deliver(
      sharedChangeBytes(holiday.node_id, {
        seq: 5,
        nodeId: beach.node_id,
        name: 'sunset.jpg',
      }),
    );
    answer(old);

    // Assert
    await waitFor(() =>
      expect(folderStore.items.map((item) => item.name)).toEqual([
        'Day 1',
        'plan.txt',
        'sunset.jpg',
      ]),
    );
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(folderStore.items.map((item) => item.name)).not.toContain('beach.jpg');
  });

  it('says that the share ended, shows nothing of it and leads back', async () => {
    // Arrange
    const socket = await goLive();
    await userEvent.dblClick(screen.getByRole('row', { name: 'beach.jpg' }));
    server.shares.delete(share);

    // Act
    socket.deliver(sharedEndedBytes(holiday.node_id, 1));

    // Assert
    expect(
      await screen.findByText('This folder is not shared with you any more'),
    ).toBeInTheDocument();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByTitle('plan.txt')).toBeNull();
    expect(screen.queryByRole('navigation', { name: 'Breadcrumb' })).toBeNull();
    expect(folderStore.items).toEqual([]);
    await userEvent.click(screen.getByRole('button', { name: 'Back to Shared with me' }));
    expect(await screen.findByText('Nothing is shared with you')).toBeInTheDocument();
  });

  it.each([
    ['the server says that the folder left the share', 2],
    ['the server gives a reason this build does not know', 9],
  ])('says that the folder is not available any more: %s', async (_case, reason) => {
    // Arrange
    const socket = await goLive();

    // Act
    socket.deliver(sharedEndedBytes(holiday.node_id, reason));

    // Assert
    expect(await screen.findByText('This folder is not available any more')).toBeInTheDocument();
  });

  it('says the same when the folder is opened or read again after the end', async () => {
    // Arrange
    const socket = await goLive();
    server.shares.delete(share);

    // Act
    socket.deliver(sharedOpenedBytes(holiday.node_id));
    const reread = await screen.findByText('This folder is not available any more');
    navigate(`/shared/${share}/${day1.node_id}`);

    // Assert
    expect(reread).toBeInTheDocument();
    await waitFor(() =>
      expect(server.requests.some((r) => r.path.endsWith(`/nodes/${day1.node_id}`))).toBe(true),
    );
    expect(await screen.findByText('This folder is not available any more')).toBeInTheDocument();
    expect(socket.closedWith).toBeNull();
  });

  it('keeps a folder that is too large for live updates open and says that it has none', async () => {
    // Arrange
    const socket = await goLive();

    // Act
    socket.deliver(sharedEndedBytes(holiday.node_id, 3));

    // Assert
    expect(await screen.findByText('This folder has no live updates.')).toBeInTheDocument();
    expect(screen.getByTitle('beach.jpg')).toBeInTheDocument();
  });

  it('shows the own files again after the shared folder', async () => {
    // Arrange
    server.add(server.root, { name: 'mine.txt', kind: 'file', media_type: 'application/pdf' });
    const socket = await goLive();

    // Act
    navigate('/');

    // Assert
    expect(await screen.findByTitle('mine.txt')).toBeInTheDocument();
    expect(socket.sent.at(-1)?.[0]).toBe(0x11);
    expect(await menuOf('mine.txt')).toContain('Share…');
  });
});
