import { describe, expect, it } from 'vitest';
import type { GoogleDriveConnection } from '$lib/api';
import {
  actionsOf,
  callbackOutcome,
  failureText,
  finishText,
  pageState,
  progressText,
  spaceText,
  timeLeftText,
  type PageInput,
  type PageState,
  type RunState,
  type RunView,
} from './view';

const CONNECTED: GoogleDriveConnection = {
  state: 'connected',
  google_email: 'marta@gmail.com',
  connected_at: '2026-12-20T10:00:00Z',
};

function run(state: RunState, over: Partial<RunView> = {}): RunView {
  return {
    id: '0190aaaa-0000-7000-8000-0000000000d1',
    state,
    failure: null,
    filesTotal: 60_950,
    filesDone: 1_204,
    bytesTotal: 398_000_000_000,
    bytesDone: 12_300_000_000,
    skipped: 0,
    firstSkipped: [],
    freeBytes: 1_200_000_000_000,
    timeLeftS: null,
    ...over,
  };
}

function input(over: Partial<PageInput> = {}): PageInput {
  return { featureOff: false, connection: CONNECTED, run: null, choosing: false, ...over };
}

describe('the import page: each state shows the right actions (AZ-4726 check 1)', () => {
  it.each<[string, PageInput, PageState, string[]]>([
    ['feature off', input({ featureOff: true }), 'feature-off', []],
    [
      'not connected',
      input({ connection: { state: 'not_connected', google_email: null, connected_at: null } }),
      'not-connected',
      ['connect'],
    ],
    ['connected, no run yet', input(), 'connected', ['choose', 'disconnect']],
    ['choosing', input({ choosing: true }), 'choosing', ['start', 'back']],
    ['planning', input({ run: run('planning') }), 'planning', ['pause', 'cancel', 'disconnect']],
    ['running', input({ run: run('running') }), 'running', ['pause', 'cancel', 'disconnect']],
    ['paused', input({ run: run('paused') }), 'paused', ['resume', 'cancel', 'disconnect']],
    [
      'done, not syncing',
      input({ run: run('done') }),
      'done',
      ['keep-in-sync', 'import-again', 'disconnect'],
    ],
    [
      'done, keeping in sync',
      input({ run: run('syncing') }),
      'done',
      ['keep-in-sync', 'disconnect'],
    ],
    [
      'reconnect needed',
      input({ connection: { ...CONNECTED, state: 'reconnect_needed' } }),
      'reconnect-needed',
      ['reconnect', 'disconnect'],
    ],
    ['a cancelled run', input({ run: run('cancelled') }), 'connected', ['choose', 'disconnect']],
    ['still loading', input({ connection: null }), 'loading', []],
  ])('%s', (_name, given, state, actions) => {
    // Act
    const found = pageState(given);

    // Assert
    expect(found).toBe(state);
    expect(actionsOf(found, given.run)).toEqual(actions);
  });

  it('shows a run under way even while the form was open, so nothing starts a second one', () => {
    // Arrange
    const given = input({ run: run('running'), choosing: true });

    // Act
    const state = pageState(given);

    // Assert
    expect(state).toBe('running');
  });
});

describe('the import page: what the cards say', () => {
  it('counts files and bytes done of the total', () => {
    // Act
    const text = progressText(run('running'));

    // Assert
    expect(text).toBe('1,204 of 60,950 files · 12.3 GB of 398.0 GB');
  });

  it.each<[number | null, string | null]>([
    [null, null],
    [42, 'Less than a minute left'],
    [61, 'About 2 min left'],
    [3_600, 'About 1 h left'],
    [7_500, 'About 2 h 5 min left'],
  ])('shows %s seconds left as %s', (seconds, text) => {
    // Act
    const found = timeLeftText(seconds);

    // Assert
    expect(found).toBe(text);
  });

  it('gives the space check once the run is planned, and nothing while it plans', () => {
    // Act
    const planned = spaceText(run('running'));
    const planning = spaceText(run('planning'));

    // Assert
    expect(planned).toBe('This needs 398.0 GB. You have 1.2 TB free.');
    expect(planning).toBeNull();
  });

  it('ends with the files and bytes copied, and the skipped count only when there is one', () => {
    // Arrange
    const finished = run('done', { filesDone: 60_950, bytesDone: 397_000_000_000 });

    // Act
    const clean = finishText(finished);
    const skipped = finishText({ ...finished, skipped: 50 });

    // Assert
    expect(clean).toBe('Google Drive import finished: 60,950 files, 397.0 GB.');
    expect(skipped).toBe(
      'Google Drive import finished: 60,950 files, 397.0 GB. 50 skipped (see list).',
    );
  });

  it('says how much space a refused run needs and how much is free', () => {
    // Arrange
    const refused = run('failed', { failure: 'no_space', freeBytes: 100_000_000_000 });

    // Act
    const text = failureText(refused);

    // Assert
    expect(text).toBe('There is not enough space. This needs 398.0 GB; there is 100.0 GB free.');
  });

  it('says that a Drive over the limit is too large, the shared files counted', () => {
    // Arrange
    const refused = run('failed', { failure: 'drive_too_large' });

    // Act
    const text = failureText(refused);

    // Assert
    expect(text).toBe(
      'Your Google Drive is larger than this server imports at once, counting the files shared with you. ' +
        'The files copied so far stay.',
    );
  });

  it.each<[string, string | null]>([
    ['connected=1', 'Google Drive connected.'],
    ['error=access_denied', 'Google Drive was not connected.'],
    ['error=service_unavailable', 'Google could not be reached.'],
    ['error=unauthenticated', 'Your session ended before Google answered.'],
    ['', null],
  ])("tells the person how Google's callback ended: %s", (query, title) => {
    // Act
    const notice = callbackOutcome(new URLSearchParams(query));

    // Assert
    expect(notice?.title ?? null).toBe(title);
  });
});
