import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, problem, stubServer, type Reply } from '../../tests/support/http';
import type { DriveImportFrame } from '$lib/realtime';
import { followExternal, navigate } from '$lib/router';
import { session } from '$lib/session';
import GoogleDriveImportPage from './GoogleDriveImportPage.svelte';

vi.mock('$lib/router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/router')>()),
  followExternal: vi.fn(),
}));

/** The app's socket, stood in for: the test pushes the frames the page follows. */
const socket = vi.hoisted(() => ({
  listener: null as ((frame: DriveImportFrame) => void) | null,
}));
vi.mock('../app/realtime', () => ({
  realtime: {
    state: 'connecting',
    start: () => {},
    stop: () => {},
    followDriveImport: (listener: ((frame: DriveImportFrame) => void) | null) => {
      socket.listener = listener;
    },
  },
}));

const CONNECTION = '/api/v1/imports/google-drive/connection';
const RUNS = '/api/v1/imports/google-drive/runs';
const CURRENT = '/api/v1/imports/google-drive/runs/current';
const RUN_ID = '0190aaaa-0000-7000-8000-0000000000d1';
const AUTH_URL = 'https://accounts.google.com/o/oauth2/v2/auth?state=s';

const connected = (over: Record<string, unknown> = {}) =>
  json({
    state: 'connected',
    google_email: 'marta@gmail.com',
    connected_at: '2026-12-20T10:00:00Z',
    ...over,
  });

const restRun = (over: Record<string, unknown> = {}) => ({
  id: RUN_ID,
  state: 'running',
  failure: null,
  choices: { target: 'Google Drive', folders: [], include_shared: false, keep_in_sync: true },
  files_total: 10,
  bytes_total: 10_000_000_000,
  free_bytes: 1_200_000_000_000,
  files_done: 2,
  bytes_done: 2_000_000_000,
  already_there: 0,
  skipped: 0,
  first_skipped: [],
  started_at: '2026-12-20T10:00:00Z',
  finished_at: null,
  ...over,
});

const frame = (over: Partial<DriveImportFrame> = {}): DriveImportFrame => ({
  type: 'driveImport',
  runId: RUN_ID,
  state: 'running',
  failure: null,
  filesTotal: 10,
  filesDone: 4,
  bytesTotal: 10_000_000_000,
  bytesDone: 4_000_000_000,
  skipped: 0,
  firstSkipped: [],
  timeLeftS: null,
  freeBytes: 1_200_000_000_000,
  ...over,
});

/** The routes every test needs; a test overrides the ones it is about. */
function serve(over: Record<string, Reply> = {}) {
  return stubServer({
    'GET /api/v1/accounts/me/quota': json({
      limit_bytes: null,
      effective_limit: 100_000_000_000,
      used: 0,
      reserved: 0,
      shared_free: null,
    }),
    [`GET ${CONNECTION}`]: connected(),
    [`GET ${CURRENT}`]: problem(404, 'not_found'),
    ...over,
  });
}

const driveCalls = (calls: { method: string; url: URL }[]) =>
  calls
    .filter((call) => call.url.pathname.startsWith('/api/v1/imports/'))
    .map((call) => `${call.method} ${call.url.pathname}`);

beforeEach(() => {
  session.status = 'ready';
  session.account = null;
  socket.listener = null;
  vi.mocked(followExternal).mockClear();
  navigate('/imports/google-drive', { replace: true });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('the import page: connecting', () => {
  it('says the import is off when the server has no Google client, and offers nothing', async () => {
    // Arrange
    serve({
      [`GET ${CONNECTION}`]: problem(404, 'feature_off'),
      [`GET ${CURRENT}`]: problem(404, 'feature_off'),
    });

    // Act
    render(GoogleDriveImportPage);

    // Assert
    expect(await screen.findByText('Google Drive import is not turned on.')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Connect Google Drive' })).toBeNull();
  });

  it("sends the person to Google's address to connect", async () => {
    // Arrange
    const { calls } = serve({
      [`GET ${CONNECTION}`]: json({
        state: 'not_connected',
        google_email: null,
        connected_at: null,
      }),
      [`POST ${CONNECTION}`]: json({ authorization_url: AUTH_URL }),
    });
    const user = userEvent.setup();
    render(GoogleDriveImportPage);

    // Act
    await user.click(await screen.findByRole('button', { name: 'Connect Google Drive' }));

    // Assert
    await waitFor(() => expect(followExternal).toHaveBeenCalledWith(AUTH_URL));
    expect(driveCalls(calls)).toContain(`POST ${CONNECTION}`);
  });

  it('shows a Reconnect button when Google no longer accepts the connection', async () => {
    // Arrange
    serve({
      [`GET ${CONNECTION}`]: connected({ state: 'reconnect_needed' }),
      [`POST ${CONNECTION}`]: json({ authorization_url: AUTH_URL }),
    });
    const user = userEvent.setup();
    render(GoogleDriveImportPage);

    // Act
    await user.click(await screen.findByRole('button', { name: 'Reconnect' }));

    // Assert
    await waitFor(() => expect(followExternal).toHaveBeenCalledWith(AUTH_URL));
  });

  it("tells the person once that Google's callback connected the Drive", async () => {
    // Arrange
    serve();
    navigate('/imports/google-drive?connected=1', { replace: true });

    // Act
    render(GoogleDriveImportPage);

    // Assert
    expect(await screen.findByText('Google Drive connected.')).toBeInTheDocument();
    expect(await screen.findByTestId('drive-connected')).toHaveTextContent('marta@gmail.com');
  });
});

describe('the import page: what it does when a read or an answer fails', () => {
  it('does not follow an authorization address the app does not open, and says so', async () => {
    // Arrange
    serve({
      [`GET ${CONNECTION}`]: json({
        state: 'not_connected',
        google_email: null,
        connected_at: null,
      }),
      [`POST ${CONNECTION}`]: json({ authorization_url: 'javascript:alert(1)' }),
    });
    const user = userEvent.setup();
    render(GoogleDriveImportPage);

    // Act
    await user.click(await screen.findByRole('button', { name: 'Connect Google Drive' }));

    // Assert
    expect(await screen.findByText('Google Drive could not be connected.')).toBeInTheDocument();
    expect(followExternal).not.toHaveBeenCalled();
  });

  it('offers no Start while the run could not be read, and reads it again on Retry', async () => {
    // Arrange
    let answers = 0;
    serve({
      [`GET ${CURRENT}`]: () => (++answers === 1 ? problem(500, 'internal') : json(restRun())),
    });
    const user = userEvent.setup();
    render(GoogleDriveImportPage);
    expect(
      await screen.findByText('The Google Drive import could not be loaded.'),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Choose what to copy' })).toBeNull();

    // Act
    await user.click(screen.getByRole('button', { name: 'Retry' }));

    // Assert
    expect(await screen.findByTestId('drive-progress')).toHaveTextContent('2 of 10 files');
  });
});

describe('the import page: choosing and starting', () => {
  it('starts the whole Drive into "Google Drive", without shared files and keeping in sync', async () => {
    // Arrange
    const { calls } = serve({ [`POST ${RUNS}`]: json(restRun({ state: 'planning' }), 201) });
    const user = userEvent.setup();
    render(GoogleDriveImportPage);
    await user.click(await screen.findByRole('button', { name: 'Choose what to copy' }));

    // Act
    await user.click(screen.getByRole('button', { name: 'Start import' }));

    // Assert
    expect(await screen.findByText('Listing your Drive…')).toBeInTheDocument();
    const started = calls.find((call) => call.method === 'POST' && call.url.pathname === RUNS);
    expect(started?.body).toEqual({
      target: 'Google Drive',
      include_shared: false,
      keep_in_sync: true,
    });
  });
});

describe('the import page: progress comes only from realtime frames (AZ-4726 check 2)', () => {
  it('follows each pushed frame, and asks the server nothing more while time passes', async () => {
    // Arrange
    // Every timer the page could start is fake, so 10 minutes pass at once below; real time still moves the
    // waits of the queries along.
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval'],
      shouldAdvanceTime: true,
    });
    const { calls } = serve({ [`GET ${CURRENT}`]: json(restRun()) });
    render(GoogleDriveImportPage);
    expect(await screen.findByTestId('drive-progress')).toHaveTextContent(
      '2 of 10 files · 2.0 GB of 10.0 GB',
    );
    const firstLoad = driveCalls(calls);

    // Act
    socket.listener?.(frame());
    socket.listener?.(frame({ filesDone: 7, bytesDone: 7_000_000_000, timeLeftS: 125 }));
    await waitFor(() =>
      expect(screen.getByTestId('drive-progress')).toHaveTextContent(
        '7 of 10 files · 7.0 GB of 10.0 GB',
      ),
    );
    await vi.advanceTimersByTimeAsync(10 * 60_000);

    // Assert
    expect(screen.getByTestId('drive-time-left')).toHaveTextContent('About 3 min left');
    expect(screen.getByTestId('drive-space')).toHaveTextContent(
      'This needs 10.0 GB. You have 1.2 TB free.',
    );
    expect([...firstLoad].sort()).toEqual([`GET ${CONNECTION}`, `GET ${CURRENT}`]);
    expect(driveCalls(calls)).toEqual(firstLoad);
  });

  it('drops the open form for a run started elsewhere, and ends on its finish message', async () => {
    // Arrange
    serve();
    const user = userEvent.setup();
    render(GoogleDriveImportPage);
    await user.click(await screen.findByRole('button', { name: 'Choose what to copy' }));

    // Act
    socket.listener?.(frame());
    await screen.findByTestId('drive-progress');
    socket.listener?.(frame({ state: 'done', filesDone: 10, bytesDone: 10_000_000_000 }));

    // Assert
    expect(await screen.findByTestId('drive-finished')).toHaveTextContent(
      'Google Drive import finished: 10 files, 10.0 GB.',
    );
    expect(screen.queryByRole('button', { name: 'Start import' })).toBeNull();
  });

  it('offers Resume and Cancel on a paused run, and no Pause', async () => {
    // Arrange
    serve({ [`GET ${CURRENT}`]: json(restRun({ state: 'paused' })) });

    // Act
    render(GoogleDriveImportPage);

    // Assert
    expect(await screen.findByRole('button', { name: 'Resume' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Cancel import' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Pause' })).toBeNull();
  });

  it('resumes a paused run with one call', async () => {
    // Arrange
    const { calls } = serve({
      [`GET ${CURRENT}`]: json(restRun({ state: 'paused' })),
      [`PATCH ${CURRENT}`]: json(restRun()),
    });
    const user = userEvent.setup();
    render(GoogleDriveImportPage);

    // Act
    await user.click(await screen.findByRole('button', { name: 'Resume' }));

    // Assert
    expect(await screen.findByRole('button', { name: 'Pause' })).toBeInTheDocument();
    const patches = calls.filter((call) => call.method === 'PATCH');
    expect(patches.map((call) => call.body)).toEqual([{ action: 'resume' }]);
  });
});

describe('the import page: done', () => {
  it('shows the finish message, the skipped files with their reasons, and Keep in sync on', async () => {
    // Arrange
    serve({
      [`GET ${CURRENT}`]: json(
        restRun({
          state: 'syncing',
          files_done: 10,
          bytes_done: 10_000_000_000,
          skipped: 2,
          first_skipped: [
            { path: 'Forms/Survey', reason: 'a Google Form cannot be exported' },
            { path: 'Notes', reason: 'a shortcut' },
          ],
        }),
      ),
    });

    // Act
    render(GoogleDriveImportPage);

    // Assert
    expect(await screen.findByTestId('drive-finished')).toHaveTextContent(
      'Google Drive import finished: 10 files, 10.0 GB. 2 skipped (see list).',
    );
    expect(screen.getByRole('switch', { name: 'Keep in sync' })).toBeChecked();
    expect(screen.getByText('Forms/Survey')).toBeInTheDocument();
    expect(screen.getByText('a Google Form cannot be exported')).toBeInTheDocument();
  });

  it('turns Keep in sync off with one call', async () => {
    // Arrange
    const { calls } = serve({
      [`GET ${CURRENT}`]: json(restRun({ state: 'syncing', files_done: 10 })),
      [`PATCH ${CURRENT}`]: json(restRun({ state: 'done', files_done: 10 })),
    });
    const user = userEvent.setup();
    render(GoogleDriveImportPage);

    // Act
    await user.click(await screen.findByRole('switch', { name: 'Keep in sync' }));

    // Assert
    await waitFor(() =>
      expect(screen.getByRole('switch', { name: 'Keep in sync' })).not.toBeChecked(),
    );
    const patches = calls.filter((call) => call.method === 'PATCH');
    expect(patches.map((call) => call.body)).toEqual([{ action: 'sync_off' }]);
  });
});

describe('the import page: disconnecting asks first (AZ-4726 check 3)', () => {
  it('sends nothing when the person cancels, and one delete when they confirm', async () => {
    // Arrange
    const { calls } = serve({ [`DELETE ${CONNECTION}`]: new Response(null, { status: 204 }) });
    const user = userEvent.setup();
    render(GoogleDriveImportPage);
    const open = await screen.findByRole('button', { name: 'Disconnect…' });

    // Act
    await user.click(open);
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    const afterCancel = calls.filter((call) => call.method === 'DELETE').length;
    await user.click(screen.getByRole('button', { name: 'Disconnect…' }));
    await user.click(screen.getByRole('button', { name: 'Disconnect' }));

    // Assert
    expect(await screen.findByRole('button', { name: 'Connect Google Drive' })).toBeInTheDocument();
    expect(afterCancel).toBe(0);
    expect(calls.filter((call) => call.method === 'DELETE')).toHaveLength(1);
  });
});
