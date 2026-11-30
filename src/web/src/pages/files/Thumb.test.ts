// AZ-3945 (amended 2026-11-20): the thumbnail of a row or grid tile by state. States arrive as pushed ThumbState
// frames; no timer asks the server, visible or hidden. The browser legs are tests/e2e/thumbnails.spec.ts.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeSocket } from '../../../tests/support/fakeSocket';
import { helloBytes, thumbStateBytes } from '../../../tests/support/realtimeFrames';
import { TreeServer, type Node } from '../../../tests/support/treeServer';
import { App } from '../../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate } from '$lib/router';
import { session } from '$lib/session';

let server: TreeServer;

const THUMB_SRC = /^\/api\/v1\/nodes\/[0-9a-f-]+\/thumbnail\?size=small$/;
const hashOf = (node: Node) => node.content_hash as string;
/** `POST /thumbnail-states` calls, counted when `fetch` is called (the fake server records a request only later). */
let stateFetches = 0;

function file(name: string, media: string, state?: string): Node {
  const node = server.add(server.root, { name, kind: 'file', media_type: media });
  if (state) server.thumbStates[hashOf(node)] = state;
  return node;
}

/** The list row (`tr`) or grid tile (`li`) whose name is `name`. */
const entryOf = (name: string) =>
  screen.getByTitle(name, { exact: true }).closest('tr, li') as HTMLElement;

async function openPage(mode: 'list' | 'grid' = 'list') {
  viewPreference.mode = mode;
  navigate('/', { replace: true });
  const view = render(App);
  await waitFor(() => expect(FakeSocket.all.length).toBeGreaterThan(0));
  return view;
}

/** The socket opened and said Hello; the client answers pings by itself from here on. */
async function goLive() {
  const socket = FakeSocket.last;
  socket.autoPong = true;
  socket.open();
  socket.deliver(helloBytes());
  await waitFor(() => expect(socket.sent.length).toBeGreaterThan(0));
  return socket;
}

function setVisibility(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => state });
  Object.defineProperty(document, 'hidden', { configurable: true, get: () => state === 'hidden' });
  document.dispatchEvent(new Event('visibilitychange'));
}

beforeEach(() => {
  FakeSocket.reset();
  server = new TreeServer();
  stateFetches = 0;
  vi.stubGlobal('fetch', (request: Request) => {
    if (request.method === 'POST' && new URL(request.url).pathname === '/api/v1/thumbnail-states')
      stateFetches += 1;
    return server.fetch(request);
  });
  session.status = 'idle';
  session.account = null;
  folderStore.thumbs = {};
  localStorage.clear();
});
afterEach(() => {
  vi.useRealTimers();
  Reflect.deleteProperty(document, 'visibilityState');
  Reflect.deleteProperty(document, 'hidden');
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('thumbnail states arrive pushed, never by a timer (AC-1, AC-2 amended)', () => {
  it('asks nothing while visible or hidden, applies a state pushed while hidden, and asks nothing on return', async () => {
    // Arrange: `still.jpg` gets no frame and stays pending across the return, so a catch-up there would have a
    // hash to ask for (refreshPendingThumbs sends nothing when nothing is pending).
    const photo = file('late.jpg', 'image/jpeg', 'pending');
    file('still.jpg', 'image/jpeg', 'pending');
    await openPage();
    await screen.findByText('late.jpg');
    const socket = await goLive();
    await waitFor(() =>
      expect(within(entryOf('still.jpg')).getByText('Preview pending')).toBeInTheDocument(),
    );
    const afterFirstLoad = stateFetches;
    const fake = () =>
      vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval'] });
    fake();

    // Act: 20 s visible, then 20 s hidden (ten of the old 2 s poll intervals each), then a pushed ready while
    // hidden, then the return and 5 s after it (the microtasks of a request a visibility handler would start
    // are drained while the timers advance).
    await vi.advanceTimersByTimeAsync(20_000);
    const whileVisible = stateFetches - afterFirstLoad;
    setVisibility('hidden');
    await vi.advanceTimersByTimeAsync(20_000);
    const whileHidden = stateFetches - afterFirstLoad;
    vi.useRealTimers();
    socket.deliver(thumbStateBytes(hashOf(photo), 2));
    await waitFor(() => expect(entryOf('late.jpg').querySelector('img')).not.toBeNull());
    fake();
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(5_000);
    const afterReturn = stateFetches - afterFirstLoad;
    vi.useRealTimers();

    // Assert
    expect({ whileVisible, whileHidden, afterReturn }).toEqual({
      whileVisible: 0,
      whileHidden: 0,
      afterReturn: 0,
    });
    expect(entryOf('late.jpg').querySelector('img')?.getAttribute('src')).toMatch(THUMB_SRC);
    expect(within(entryOf('still.jpg')).getByText('Preview pending')).toBeInTheDocument();
  });
});

describe('grid tiles show the same states as rows', () => {
  it('ready as the thumbnail image, pending as the skeleton, failed and none as the type icon', async () => {
    // Arrange
    file('a-ready.jpg', 'image/jpeg', 'ready');
    file('b-pending.jpg', 'image/jpeg', 'pending');
    file('c-failed.jpg', 'image/jpeg', 'failed');
    file('d-none.pdf', 'application/pdf');

    // Act
    await openPage('grid');
    await screen.findByText('a-ready.jpg');

    // Assert
    await waitFor(() =>
      expect(entryOf('a-ready.jpg').querySelector('img')?.getAttribute('src')).toMatch(THUMB_SRC),
    );
    expect(within(entryOf('b-pending.jpg')).getByText('Preview pending')).toBeInTheDocument();
    for (const name of ['b-pending.jpg', 'c-failed.jpg', 'd-none.pdf']) {
      expect(entryOf(name).querySelector('img'), name).toBeNull();
    }
    expect(within(entryOf('c-failed.jpg')).getByText('No preview')).toBeInTheDocument();
    expect(within(entryOf('d-none.pdf')).getByText('No preview')).toBeInTheDocument();
    expect(entryOf('c-failed.jpg').querySelector('[title="No preview"] svg')).not.toBeNull();
  });
});

describe('the pending look (AC-4)', () => {
  it.each(['list', 'grid'] as const)(
    'the %s skeleton pulses and carries the reduced-motion stop',
    async (mode) => {
      // Arrange
      file('wait.jpg', 'image/jpeg', 'pending');

      // Act
      await openPage(mode);
      await screen.findByText('wait.jpg');

      // Assert: jsdom evaluates no media query; the browser leg checks the computed animation.
      await waitFor(() =>
        expect(within(entryOf('wait.jpg')).getByText('Preview pending')).toBeInTheDocument(),
      );
      const pulse = entryOf('wait.jpg').querySelector('.animate-pulse-soft');
      expect(pulse).not.toBeNull();
      expect(pulse).toHaveClass('motion-reduce:animate-none');
    },
  );
});

describe('only thumbnail images are images (AC-5)', () => {
  it.each(['list', 'grid'] as const)(
    'in the %s view: a non-allowlisted type shows its thumbnail, PDF and HTML never an image or frame',
    async (mode) => {
      // Arrange: a ready HEIC (has a server-made thumbnail, not on the inline allowlist); a PDF and an HTML file
      // that a pushed state calls ready (no kind of preview exists for them).
      file('shot.heic', 'image/heic', 'ready');
      const pdf = file('doc.pdf', 'application/pdf');
      const page = file('page.html', 'text/html');
      const { container } = await openPage(mode);
      await screen.findByText('page.html');

      // Act
      folderStore.setThumbState(hashOf(pdf), 'ready');
      folderStore.setThumbState(hashOf(page), 'ready');

      // Assert
      await waitFor(() => expect(entryOf('shot.heic').querySelector('img')).not.toBeNull());
      const files = screen.getByRole('region', { name: 'Files' });
      const sources = [...files.querySelectorAll('img')].map((img) => img.getAttribute('src'));
      expect(sources).toHaveLength(1);
      expect(sources[0]).toMatch(THUMB_SRC);
      expect(container.querySelector('iframe, object, embed, video, audio')).toBeNull();
      expect(within(entryOf('doc.pdf')).getByText('No preview')).toBeInTheDocument();
      expect(within(entryOf('page.html')).getByText('No preview')).toBeInTheDocument();
    },
  );
});
