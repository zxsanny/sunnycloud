import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer } from '../../tests/support/treeServer';
import { App } from '../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';
import { transfer, type JobProgress } from '$lib/transfer';

let server: TreeServer;
let stopRouter: () => void;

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
  transfer.jobs = [];
});

async function openFiles() {
  navigate('/', { replace: true });
  render(App);
  await screen.findByText('This folder is empty');
}

/** A file of a folder pick: the browser sets its path below the picked folder. */
function picked(path: string): File {
  const file = new File(['x'], path.split('/').pop() ?? path);
  Object.defineProperty(file, 'webkitRelativePath', { value: path });
  return file;
}

describe('the upload controls', () => {
  it('hands a picked folder to the transfer service with the paths of its files', async () => {
    // Arrange
    const enqueue = vi.spyOn(transfer, 'enqueueUpload').mockResolvedValue({ ok: true, value: [] });
    const user = userEvent.setup();
    await openFiles();
    const files = [picked('Trip/a.txt'), picked('Trip/day-1/b.txt')];

    // Act
    await user.upload(screen.getByLabelText('Choose a folder to upload'), files);

    // Assert
    expect(enqueue).toHaveBeenCalledOnce();
    const [selection, parentId] = enqueue.mock.calls[0] ?? [];
    expect(Array.from(selection ?? []).map((file) => (file as File).webkitRelativePath)).toEqual([
      'Trip/a.txt',
      'Trip/day-1/b.txt',
    ]);
    expect(parentId).toBe(server.root.node_id);
  });

  it('offers a folder picker that takes a whole folder', async () => {
    // Arrange
    await openFiles();

    // Act
    const input = screen.getByLabelText('Choose a folder to upload');

    // Assert
    expect(input).toHaveAttribute('webkitdirectory');
    expect(screen.getByRole('button', { name: 'Upload folder' })).toBeEnabled();
  });

  it('gives every pick a fresh input, so a picked list is never emptied under the service', async () => {
    // Arrange
    const enqueue = vi.spyOn(transfer, 'enqueueUpload').mockResolvedValue({ ok: true, value: [] });
    const user = userEvent.setup();
    await openFiles();
    const first = screen.getByLabelText('Choose files to upload');

    // Act
    await user.upload(first, new File(['a'], 'a.txt'));
    await user.upload(screen.getByLabelText('Choose files to upload'), new File(['b'], 'b.txt'));

    // Assert
    expect(screen.getByLabelText('Choose files to upload')).not.toBe(first);
    await waitFor(() => expect(enqueue).toHaveBeenCalledTimes(2));
    expect(Array.from(enqueue.mock.calls[0]?.[0] ?? []).map((f) => (f as File).name)).toEqual([
      'a.txt',
    ]);
  });
});

describe('the transfers panel: a selection of several files', () => {
  const group = (extra: Partial<JobProgress> = {}): JobProgress => ({
    id: 'up-7',
    direction: 'upload',
    name: 'Screenshots · 148 files',
    parentId: 'p',
    size: 0,
    state: 'running',
    phase: null,
    bytesDone: 0,
    lanes: 0,
    files: { done: 92, total: 148 },
    ...extra,
  });

  it('shows "N of M" with a bar of the files and cancels the whole selection', async () => {
    // Arrange
    const cancel = vi.spyOn(transfer, 'cancelUpload').mockImplementation(() => {});
    const user = userEvent.setup();
    await openFiles();

    // Act
    transfer.jobs.push(group());
    const bar = await screen.findByRole('progressbar', {
      name: 'Screenshots · 148 files uploaded',
    });
    await user.click(screen.getByRole('button', { name: 'Cancel Screenshots · 148 files' }));

    // Assert
    expect(bar).toHaveAttribute('aria-valuenow', '62');
    expect(screen.getByText('92 of 148')).toBeInTheDocument();
    expect(cancel).toHaveBeenCalledExactlyOnceWith('up-7');
  });

  it('shows the error line and the count of a failed selection, with Dismiss and no Retry', async () => {
    // Arrange
    await openFiles();

    // Act
    transfer.jobs.push(
      group({
        state: 'failed',
        error: 'ParentNotFound',
        errorText: 'The folder "Screenshots" could not be created: The folder no longer exists.',
        files: { done: 3, total: 148 },
      }),
    );

    // Assert
    expect(
      await screen.findByText(
        'The folder "Screenshots" could not be created: The folder no longer exists.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByText('3 of 148 files uploaded · 145 not uploaded')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /^Retry/ })).toBeNull();
    expect(
      screen.getByRole('button', { name: 'Dismiss Screenshots · 148 files' }),
    ).toBeInTheDocument();
  });

  it('says how many files a cancelled selection left committed', async () => {
    // Arrange
    await openFiles();

    // Act
    transfer.jobs.push(group({ state: 'cancelled', files: { done: 100, total: 300 } }));

    // Assert
    expect(await screen.findByText('Cancelled · 100 of 300 files uploaded')).toBeInTheDocument();
  });
});
