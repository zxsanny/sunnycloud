import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer } from '../../../tests/support/treeServer';
import { App } from '../../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate } from '$lib/router';
import { session } from '$lib/session';

let server: TreeServer;

function photo(name: string) {
  const node = server.add(server.root, { name, kind: 'file', media_type: 'image/jpeg' });
  server.thumbStates[node.content_hash as string] = 'ready';
  return node;
}

function open() {
  viewPreference.mode = 'list';
  navigate('/', { replace: true });
  return render(App);
}

const row = (name: string) => screen.getByRole('row', { name });
const selectedNames = () =>
  screen
    .getAllByRole('row')
    .filter((item) => item.getAttribute('aria-selected') === 'true')
    .map((item) => item.getAttribute('aria-label'));

beforeEach(() => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  session.status = 'idle';
  session.account = null;
  folderStore.thumbs = {};
  localStorage.clear();
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('the Files page as a file manager (AZ-4701)', () => {
  it('moves and extends the selection with the arrow keys, and Enter opens (AC-4)', async () => {
    // Arrange
    for (const name of ['a.jpg', 'b.jpg', 'c.jpg', 'd.jpg']) photo(name);
    const user = userEvent.setup();
    open();
    await user.click(await screen.findByRole('row', { name: 'b.jpg' }));

    // Act
    await user.keyboard('{ArrowDown}');
    const moved = selectedNames();
    await user.keyboard('{Shift>}{ArrowDown}{/Shift}');
    const extended = selectedNames();
    await user.keyboard('{Enter}');

    // Assert
    expect(moved).toEqual(['c.jpg']);
    expect(extended).toEqual(['c.jpg', 'd.jpg']);
    expect(await screen.findByRole('dialog', { name: 'd.jpg' })).toBeInTheDocument();
  });

  it('clears the selection on Escape', async () => {
    // Arrange
    for (const name of ['a.jpg', 'b.jpg']) photo(name);
    const user = userEvent.setup();
    open();
    await user.click(await screen.findByRole('row', { name: 'a.jpg' }));
    await user.keyboard('{Shift>}{ArrowDown}{/Shift}');

    // Act
    await user.keyboard('{Escape}');

    // Assert
    expect(selectedNames()).toEqual([]);
  });

  it('steps through the photos with the arrow keys and buttons and keeps the last one selected (AC-5)', async () => {
    // Arrange
    for (const name of ['a.jpg', 'b.jpg', 'c.jpg']) photo(name);
    const user = userEvent.setup();
    open();
    await user.dblClick(await screen.findByRole('row', { name: 'b.jpg' }));
    await screen.findByRole('dialog', { name: 'b.jpg' });

    // Act
    await user.keyboard('{ArrowRight}');
    const afterKey = screen.getByRole('dialog').getAttribute('aria-label');
    await user.click(screen.getByRole('button', { name: 'Previous file' }));
    await user.click(screen.getByRole('button', { name: 'Previous file' }));
    const dialog = screen.getByRole('dialog', { name: 'a.jpg' });
    const previousOff = within(dialog).getByRole('button', { name: 'Previous file' });
    await user.keyboard('{ArrowRight}{ArrowLeft}');
    await user.click(screen.getByRole('button', { name: 'Close' }));

    // Assert
    expect(afterKey).toBe('c.jpg');
    expect(previousOff).toBeDisabled();
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(selectedNames()).toEqual(['a.jpg']);
  });

  it('skips folders when stepping and shows no arrows past the ends', async () => {
    // Arrange
    server.add(server.root, { name: 'Albums', kind: 'folder' });
    photo('only.jpg');
    const user = userEvent.setup();
    open();

    // Act
    await user.dblClick(await screen.findByRole('row', { name: 'only.jpg' }));

    // Assert
    const dialog = await screen.findByRole('dialog', { name: 'only.jpg' });
    expect(within(dialog).queryByRole('button', { name: 'Previous file' })).toBeNull();
    expect(row('Albums')).toBeInTheDocument();
  });

  it('opens a file on a tap and selects it on a long press', async () => {
    // Arrange
    for (const name of ['a.jpg', 'b.jpg']) photo(name);
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime.bind(vi) });
    open();
    const first = await screen.findByRole('row', { name: 'a.jpg' });
    vi.useFakeTimers({ shouldAdvanceTime: true });

    // Act
    await user.pointer({ keys: '[TouchA>]', target: first, pointerName: 'touch' });
    vi.advanceTimersByTime(600);
    await user.pointer({ keys: '[/TouchA]', target: first });
    const pressed = selectedNames();
    await user.pointer({ keys: '[TouchA]', target: row('b.jpg') });
    vi.useRealTimers();

    // Assert
    expect(pressed).toEqual(['a.jpg']);
    expect(selectedNames()).toEqual(['a.jpg', 'b.jpg']);
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
