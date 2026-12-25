import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer, makeNode } from '../../tests/support/treeServer';
import { App } from '../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';
import { transfer } from '$lib/transfer';

let server: TreeServer;
let stopRouter: () => void;

function open(path = '/') {
  navigate(path, { replace: true });
  return render(App);
}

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

// A role query over hundreds of rows is slow in jsdom; the entry rows are marked.
const rowCount = () => document.querySelectorAll('[data-entry]').length;

/** jsdom has no layout: the list's position is what the page reads on a scroll event, so the test sets it. */
function scrollList(px: number) {
  const list = document.querySelector<HTMLElement>('[data-virtual-list]');
  if (!list) throw new Error('no virtual list on the page');
  list.getBoundingClientRect = () =>
    ({
      top: -px,
      bottom: 0,
      left: 0,
      right: 1000,
      width: 1000,
      height: 0,
      x: 0,
      y: -px,
    }) as DOMRect;
  fireEvent.scroll(window);
}

describe('the file browser: listing and navigation', () => {
  it("lists the root in the server's order and shows the breadcrumb", async () => {
    // Arrange
    server.add(server.root, { name: 'notes.txt', kind: 'file' });
    server.add(server.root, { name: 'Photos', kind: 'folder' });

    // Act
    open();

    // Assert
    expect(await screen.findByText('Photos')).toBeInTheDocument();
    const rows = screen.getAllByRole('row').slice(1);
    // The server pages by name key alone (case folded, code-point order), not folders first.
    expect(rows[0]).toHaveTextContent('notes.txt');
    expect(rows[1]).toHaveTextContent('Photos');
    expect(await screen.findByRole('navigation', { name: 'Breadcrumb' })).toHaveTextContent(
      'Files',
    );
  });

  it('opens a folder by its id on a double click and shows the trail', async () => {
    // Arrange
    const photos = server.add(server.root, { name: 'Photos', kind: 'folder' });
    server.add(photos, { name: 'beach.jpg', kind: 'file', media_type: 'image/jpeg' });
    const user = userEvent.setup();
    open();

    // Act
    await user.dblClick(await screen.findByRole('row', { name: 'Photos' }));

    // Assert
    expect(await screen.findByText('beach.jpg')).toBeInTheDocument();
    expect(location.pathname).toBe(`/folders/${photos.node_id}`);
    await waitFor(() =>
      expect(screen.getByRole('navigation', { name: 'Breadcrumb' })).toHaveTextContent('Photos'),
    );
    expect(
      within(screen.getByRole('navigation', { name: 'Breadcrumb' })).getByRole('link', {
        name: 'Files',
      }),
    ).toHaveAttribute('href', '/');
  });

  it('opens the folder named in the address', async () => {
    // Arrange
    const photos = server.add(server.root, { name: 'Photos', kind: 'folder' });
    server.add(photos, { name: 'beach.jpg', kind: 'file' });

    // Act
    open(`/folders/${photos.node_id}`);

    // Assert
    expect(await screen.findByText('beach.jpg')).toBeInTheDocument();
  });

  it('pages by the cursor the server returned as the list scrolls, each entry once, at most 200 rows in the DOM', async () => {
    // Arrange
    for (let i = 0; i < 450; i += 1)
      server.add(server.root, { name: `f-${String(i).padStart(3, '0')}`, kind: 'file' });
    open();
    await screen.findByText('f-000');
    const seen = new Set<string>();
    const sample = () => {
      expect(rowCount()).toBeLessThanOrEqual(200);
      for (const row of document.querySelectorAll('[data-entry]'))
        seen.add(row.getAttribute('aria-label') ?? '');
    };

    // Act: down the list a window at a time, waiting where the next page is due
    for (let px = 0; px <= 450 * 52; px += 600) {
      scrollList(px);
      await tick();
      await waitFor(() => expect(document.querySelector('[data-placeholder]')).toBeNull());
      sample();
    }

    // Assert
    expect(seen.size).toBe(450);
    expect(screen.getByText('f-449')).toBeInTheDocument();
    const cursors = server.requests
      .filter((r) => r.path.endsWith('/children'))
      .map((r) => r.query.get('after'));
    expect(cursors).toEqual([null, 'c:200', 'c:400']);
    expect(new Set(folderStore.items.map((i) => i.node_id)).size).toBe(450);
  }, 30_000); // many scroll steps over hundreds of rows in jsdom: seconds on a loaded machine

  it('shows placeholder rows while the next page loads and a retry when it fails', async () => {
    // Arrange
    for (let i = 0; i < 230; i += 1)
      server.add(server.root, { name: `g-${String(i).padStart(3, '0')}`, kind: 'file' });
    let fail = true;
    let release: (r: Response) => void = () => {};
    server.intercept = (_method, path) =>
      fail && path.endsWith('/children') && server.requests.at(-1)?.query.get('after')
        ? new Promise<Response>((resolve) => (release = resolve))
        : undefined;
    const user = userEvent.setup();
    open();
    await screen.findByText('g-000');

    // Act
    scrollList(200 * 52 - 600);
    await waitFor(() =>
      expect(document.querySelectorAll('[data-placeholder]').length).toBeGreaterThan(0),
    );
    release(Response.json({ code: 'internal', status: 500 }, { status: 500 }));
    expect(await screen.findByText('The next page could not be loaded.')).toBeInTheDocument();
    fail = false;
    await user.click(screen.getByRole('button', { name: 'Try again' }));

    // Assert
    await waitFor(() => expect(folderStore.items).toHaveLength(230));
    expect(screen.queryByText('The next page could not be loaded.')).toBeNull();
  });

  it('shows the empty state with an upload action and the desktop app pointer', async () => {
    // Act
    open();

    // Assert
    expect(await screen.findByText('This folder is empty')).toBeInTheDocument();
    expect(screen.getByText(/the desktop app syncs faster/)).toBeInTheDocument();
    expect(screen.getAllByRole('button', { name: /Upload files/ }).length).toBeGreaterThan(0);
  });

  it('shows skeleton rows while the listing is slow', async () => {
    // Arrange
    let release: (r: Response) => void = () => {};
    server.intercept = (_method, path) =>
      path.endsWith('/children')
        ? new Promise<Response>((resolve) => (release = resolve))
        : undefined;

    // Act
    open();

    // Assert
    expect(await screen.findByLabelText('Loading the folder')).toBeInTheDocument();
    await waitFor(() =>
      expect(server.requests.some((r) => r.path.endsWith('/children'))).toBe(true),
    );
    release(Response.json({ items: [], next: null }));
    expect(await screen.findByText('This folder is empty')).toBeInTheDocument();
  });

  it('offers a retry when the folder cannot be loaded', async () => {
    // Arrange
    let failing = true;
    server.intercept = (_method, path) =>
      failing && path.endsWith('/children')
        ? Response.json({ code: 'internal', status: 500 }, { status: 500 })
        : undefined;
    server.add(server.root, { name: 'back.txt', kind: 'file' });
    const user = userEvent.setup();
    open();
    await screen.findByText('This folder could not be loaded.');
    failing = false;

    // Act
    await user.click(screen.getByRole('button', { name: 'Retry' }));

    // Assert
    expect(await screen.findByText('back.txt')).toBeInTheDocument();
  });

  it('renders hostile names as plain text and creates no element from them', async () => {
    // Arrange
    server.add(server.root, { name: '<img src=x onerror=alert(1)>', kind: 'file' });
    server.add(server.root, { name: '"><script>alert(1)</script>', kind: 'file' });
    server.add(server.root, { name: 'a‮b', kind: 'file' });
    const long = `${'n'.repeat(251)}.txt`;
    server.add(server.root, { name: long, kind: 'file' });

    // Act
    const { container } = open();

    // Assert
    expect(await screen.findByText('<img src=x onerror=alert(1)>')).toBeInTheDocument();
    expect(container.querySelector('img[src="x"]')).toBeNull();
    expect(container.querySelector('script')).toBeNull();
    expect(screen.getByText('"><script>alert(1)</script>')).toBeInTheDocument();
    expect(screen.getByText('a‮b')).toBeInTheDocument();
    const longName = screen.getByText(long);
    expect(longName).toHaveAttribute('title', long);
    expect(longName).toHaveClass('truncate');
  });
});

describe('the file browser: views and uploads', () => {
  it('keeps the chosen view after a reload and falls back to the list when storage is blocked', async () => {
    // Arrange
    server.add(server.root, { name: 'a.jpg', kind: 'file', media_type: 'image/jpeg' });
    const user = userEvent.setup();
    const first = open();
    await screen.findByText('a.jpg');

    // Act
    await user.click(screen.getByRole('button', { name: 'Photo grid' }));
    first.unmount();
    viewPreference.mode = 'list';
    open();
    await screen.findByText('a.jpg');

    // Assert
    expect(screen.getByRole('button', { name: 'Photo grid' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    expect(screen.queryByRole('table')).toBeNull();
  });

  it('shows a folder that sorts after 200 files among the folder tiles before any scrolling', async () => {
    // Arrange
    for (let i = 0; i < 230; i += 1) server.add(server.root, { name: `f-${i}`, kind: 'file' });
    server.add(server.root, { name: 'zebra', kind: 'folder' });
    viewPreference.set('grid');

    // Act
    open();

    // Assert
    const tiles = await screen.findByRole('rowgroup', { name: 'Folders' });
    expect(within(tiles).getByRole('row', { name: 'zebra' })).toBeInTheDocument();
    expect(folderStore.items).toHaveLength(200);
  });

  it('works with blocked storage and shows the list', async () => {
    // Arrange
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new DOMException('blocked', 'SecurityError');
    });
    server.add(server.root, { name: 'a.txt', kind: 'file' });

    // Act
    open();

    // Assert
    expect(await screen.findByRole('table')).toBeInTheDocument();
  });

  it('hands the chosen files and the open folder to the transfer service', async () => {
    // Arrange
    const enqueue = vi.spyOn(transfer, 'enqueueUpload').mockResolvedValue({ ok: true, value: [] });
    const user = userEvent.setup();
    open();
    await screen.findByText('This folder is empty');
    const files = [new File(['a'], 'a.txt'), new File(['b'], 'b.txt')];

    // Act
    await user.upload(screen.getByLabelText('Choose files to upload'), files);

    // Assert: the picked list itself (read lazily by the service), not a copy of it.
    expect(enqueue).toHaveBeenCalledOnce();
    const [selection, parentId] = enqueue.mock.calls[0] ?? [];
    expect(Array.from(selection ?? [])).toEqual(files);
    expect(parentId).toBe(server.root.node_id);
  });

  it('shows the refusal text when a selection is refused', async () => {
    // Arrange
    vi.spyOn(transfer, 'enqueueUpload').mockResolvedValue({
      ok: false,
      error: { code: 'TooManyFiles', text: 'This selection has 100,001 files.' },
    });
    const user = userEvent.setup();
    open();
    await screen.findByText('This folder is empty');

    // Act
    await user.upload(screen.getByLabelText('Choose files to upload'), new File(['a'], 'a.txt'));

    // Assert
    expect(await screen.findByText('This selection has 100,001 files.')).toBeInTheDocument();
  });

  it('says so when files are chosen before the folder has finished loading', async () => {
    // Arrange
    open();
    const input = screen.getByLabelText('Choose files to upload');

    // Act
    fireEvent.change(input, { target: { files: [new File(['a'], 'early.txt')] } });

    // Assert
    expect(await screen.findByText(/The folder is still loading/)).toBeInTheDocument();
    expect(transfer.jobs).toHaveLength(0);
  });

  it('uploads dropped files and folders with their paths, and names the empty folders to create', async () => {
    // Arrange
    const enqueue = vi.spyOn(transfer, 'enqueueUpload').mockResolvedValue({ ok: true, value: [] });
    open();
    const region = await screen.findByRole('region', { name: 'Files' });
    await screen.findByText('This folder is empty');
    const loose = new File(['a'], 'a.txt');
    const nested = new File(['n'], 'n.txt');
    const folder = dirEntry('/Trip', [
      dirEntry('/Trip/day-1', [fileEntry('/Trip/day-1/n.txt', nested)]),
      dirEntry('/Trip/empty', []),
    ]);
    const dataTransfer = {
      items: [
        { kind: 'file', getAsFile: () => loose, webkitGetAsEntry: () => ({ isDirectory: false }) },
        { kind: 'file', getAsFile: () => new File([], 'Trip'), webkitGetAsEntry: () => folder },
      ],
    };

    // Act
    const drop = new Event('drop', { bubbles: true, cancelable: true });
    Object.defineProperty(drop, 'dataTransfer', { value: dataTransfer });
    region.dispatchEvent(drop);

    // Assert
    await waitFor(() =>
      expect(enqueue).toHaveBeenCalledExactlyOnceWith(
        [{ file: loose }, { file: nested, relativePath: 'Trip/day-1/n.txt' }],
        server.root.node_id,
        ['Trip/empty'],
        null,
      ),
    );
  });
});

/** A dropped file as the browser's entry API gives it. */
function fileEntry(fullPath: string, file: File) {
  return { isDirectory: false, fullPath, file: (done: (file: File) => void) => done(file) };
}

/** A dropped folder: its reader answers once with the children, then with none (as browsers do). */
function dirEntry(fullPath: string, children: object[]) {
  return {
    isDirectory: true,
    fullPath,
    createReader: () => {
      let given = false;
      return {
        readEntries: (done: (entries: object[]) => void) => {
          done(given ? [] : children);
          given = true;
        },
      };
    },
  };
}

describe('the transfers panel', () => {
  function addJob(extra: Partial<(typeof transfer.jobs)[number]> = {}) {
    transfer.jobs.push({
      id: 'up-1',
      direction: 'upload',
      name: 'movie.mov',
      parentId: 'p',
      size: 1000,
      state: 'running',
      phase: 'sending',
      bytesDone: 430,
      lanes: 4,
      ...extra,
    });
  }

  it('shows bytes, percent and lanes of a running job and cancels it', async () => {
    // Arrange
    const cancel = vi.spyOn(transfer, 'cancelUpload').mockImplementation(() => {});
    const user = userEvent.setup();
    open();
    await screen.findByText('This folder is empty');

    // Act
    addJob();
    const bar = await screen.findByRole('progressbar', { name: 'movie.mov uploaded' });
    await user.click(screen.getByRole('button', { name: 'Cancel movie.mov' }));

    // Assert
    expect(bar).toHaveAttribute('aria-valuenow', '43');
    expect(screen.getByText(/430 B of 1 kB · 4 lanes/)).toBeInTheDocument();
    expect(cancel).toHaveBeenCalledExactlyOnceWith('up-1');
  });

  it('shows the error line of a failed job and retries it', async () => {
    // Arrange
    const retry = vi.spyOn(transfer, 'retryUpload').mockImplementation(() => {});
    const user = userEvent.setup();
    open();
    await screen.findByText('This folder is empty');

    // Act
    addJob({ state: 'failed', error: 'QuotaExceeded', errorText: 'Storage quota reached.' });
    await user.click(await screen.findByRole('button', { name: 'Retry movie.mov' }));

    // Assert
    expect(screen.getByText('Not uploaded: Storage quota reached.')).toBeInTheDocument();
    expect(retry).toHaveBeenCalledExactlyOnceWith('up-1');
  });

  it('dismisses a finished job without touching the others', async () => {
    // Arrange
    const dismiss = vi.spyOn(transfer, 'dismiss').mockImplementation(() => {});
    const user = userEvent.setup();
    open();
    await screen.findByText('This folder is empty');
    addJob({ state: 'done' });

    // Act
    await user.click(await screen.findByRole('button', { name: 'Dismiss movie.mov' }));

    // Assert
    expect(dismiss).toHaveBeenCalledExactlyOnceWith('up-1');
  });
});

void makeNode;
