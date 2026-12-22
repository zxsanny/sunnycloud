import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, problem, stubServer, type Reply } from '../../tests/support/http';
import { formatBytes } from '$lib/format';
import { navigate } from '$lib/router';
import { ME, serve, useAdminSession } from './adminDataServersKit';
import LendStorageSection from './account/LendStorageSection.svelte';
import AdminPage from './AdminPage.svelte';

const NAS = '0190cccc-0000-7000-8000-000000000001';
const nas = (over: Record<string, unknown> = {}) => ({
  id: NAS,
  account_id: ME,
  name: 'Living room NAS',
  state: 'joined',
  added_at: '2026-12-01T09:00:00Z',
  joined_at: '2026-12-01T10:00:00Z',
  removed_at: null,
  last_contact_at: '2026-12-05T10:30:00Z',
  limit_bytes: 500_000_000_000,
  used_bytes: 100_000_000_000,
  free_bytes: 400_000_000_000,
  files: 3,
  proven_files: 2,
  proven_bytes: 1,
  giving_back: 0,
  needs_new_join: false,
  ...over,
});

const OWN = 'GET /api/v1/storage-machines';
const own = (items: unknown[], may_lend = true) => json({ items, may_lend });

describe('Account page: storage you lend (AZ-4745 AC-1)', () => {
  afterEach(() => vi.unstubAllGlobals());

  const show = (replies: Record<string, Reply>) => {
    const server = stubServer(replies);
    render(LendStorageSection);
    return server;
  };

  it('shows the code once with the command, and nothing of the code in the command', async () => {
    // Arrange
    const { calls } = show({
      [OWN]: own([]),
      'POST /api/v1/storage-machines': json({
        id: NAS,
        join_code: 'sm-ONLY-ONCE',
        join_code_expires_at: '2026-12-06T10:30:00Z',
      }),
    });
    await userEvent.type(await screen.findByLabelText('Computer name'), 'Living room NAS');

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Add computer' }));
    const code = (await screen.findByTestId('lend-join-code')).textContent;
    const command = screen.getByTestId('lend-command').textContent;
    await userEvent.click(screen.getByRole('button', { name: 'Close' }));

    // Assert
    expect(code).toContain('sm-ONLY-ONCE');
    expect(command).toContain('storage-machine.sh join');
    expect(command).not.toContain('sm-ONLY-ONCE');
    expect(calls.find((call) => call.method === 'POST')?.body).toEqual({ name: 'Living room NAS' });
    expect(screen.queryByText(/sm-ONLY-ONCE/)).not.toBeInTheDocument();
  });

  it('shows state, space and checked copies, and removes only after the confirmation', async () => {
    // Arrange
    const { calls } = show({
      [OWN]: own([nas()]),
      [`DELETE /api/v1/storage-machines/${NAS}`]: new Response(null, { status: 204 }),
    });
    await screen.findByText('Getting copies');

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Remove Living room NAS' }));
    const before = calls.filter((call) => call.method === 'DELETE').length;
    await userEvent.click(screen.getByRole('button', { name: 'Remove computer' }));

    // Assert
    expect(screen.getByText(/2 of 3 checked/)).toBeInTheDocument();
    expect(before).toBe(0);
    expect(calls.filter((call) => call.method === 'DELETE')).toHaveLength(1);
  });

  it('offers no form to a person who may not lend', async () => {
    // Arrange

    // Act
    show({ [OWN]: own([], false) });

    // Assert
    expect(await screen.findByText(/ask your administrator/)).toBeInTheDocument();
    expect(screen.queryByLabelText('Computer name')).not.toBeInTheDocument();
  });
});

describe('Admin page: lent computers (AZ-4745 AC-2)', () => {
  useAdminSession();
  beforeEach(() => navigate('/admin?tab=lent-computers', { replace: true }));

  const ALL = 'GET /api/v1/admin/storage-machines';
  const all = (over: Record<string, unknown> = {}) =>
    json({
      items: [],
      may_lend: [],
      erasing_stopped_at: null,
      added_bytes: 0,
      moved_files: 0,
      moved_bytes: 0,
      ...over,
    });
  const user = {
    id: ME,
    display_name: 'Marta Hryn',
    role: 'user',
    state: 'active',
    used: 0,
    limit: null,
    last_login: null,
  };
  const start = (over: Record<string, Reply>) => {
    const server = serve({
      'GET /api/v1/admin/users': json({
        default_quota_bytes: null,
        shared_free_bytes: 1,
        items: [user],
      }),
      ...over,
    });
    render(AdminPage);
    return server;
  };

  it('names the owner of each computer and lets a person lend', async () => {
    // Arrange
    const url = `PUT /api/v1/admin/users/${ME}/storage-lending`;
    const { calls } = start({
      [ALL]: all({ items: [nas()] }),
      [url]: new Response(null, { status: 204 }),
    });
    await screen.findByText('Living room NAS');

    // Act
    await userEvent.click(await screen.findByRole('button', { name: 'Allow Marta Hryn lending' }));

    // Assert
    expect(await screen.findByRole('button', { name: 'Stop Marta Hryn lending' })).toBeEnabled();
    expect(calls.find((call) => call.method === 'PUT')?.body).toEqual({ may_lend: true });
    expect(screen.getAllByText('Marta Hryn').length).toBeGreaterThan(1);
  });

  it('says how much room lending adds and what lies only on lent computers', async () => {
    // Arrange
    const pool = { added_bytes: 300_000_000_000, moved_files: 2, moved_bytes: 5_000_000_000 };

    // Act
    start({ [ALL]: all({ items: [nas()], ...pool }) });

    // Assert
    const line = (await screen.findByText(/to the shared space/)).textContent;
    expect(line).toContain(formatBytes(pool.added_bytes));
    expect(line).toContain(`2 files (${formatBytes(pool.moved_bytes)}) lie only on them`);
  });

  it('keeps the mass deletion notice when the server refuses the release, and drops it after one', async () => {
    // Arrange
    let refuse = true;
    start({
      [ALL]: all({ erasing_stopped_at: '2026-12-05T10:30:00Z' }),
      'POST /api/v1/admin/storage-erase-releases': () =>
        refuse ? problem(503, 'unavailable') : new Response(null, { status: 204 }),
    });
    const button = await screen.findByRole('button', { name: 'They were meant to go' });

    // Act
    await userEvent.click(button);
    const refused = await screen.findByText('The server refused this change.');
    const stillThere = screen.queryByText(/deleted within one day/) !== null;
    refuse = false;
    await userEvent.click(button);

    // Assert
    expect(refused).toBeTruthy();
    expect(stillThere).toBe(true);
    expect(screen.queryByText(/deleted within one day/)).not.toBeInTheDocument();
  });
});
