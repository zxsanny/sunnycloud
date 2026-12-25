import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, stubServer, type Reply } from '../../tests/support/http';
import { navigate } from '$lib/router';
import { session } from '$lib/session';
import AdminPage from './AdminPage.svelte';

const ME = '0190aaaa-0000-7000-8000-0000000000aa';
const OTHER = '0190aaaa-0000-7000-8000-0000000000cc';
const OFF = '0190aaaa-0000-7000-8000-0000000000dd';
const GONE = '0190aaaa-0000-7000-8000-0000000000ee';

const accountView = (role: 'admin' | 'user') => ({
  id: ME,
  display_name: 'Marta Hryn',
  role,
  identities: [
    { provider: 'github', email: 'marta@example.org', last_login_at: '2026-11-02T10:00:00Z' },
  ],
  quota: {
    limit_bytes: null,
    effective_limit: 100_000_000_000,
    used: 0,
    reserved: 0,
    shared_free: null,
  },
  root_node_id: '0190aaaa-0000-7000-8000-0000000000bb',
  activity_kept_days: 365,
});

const user = (id: string, over: Record<string, unknown> = {}) => ({
  id,
  display_name: id === ME ? 'Marta Hryn' : id === OTHER ? 'Daria Koval' : `Person ${id.slice(-2)}`,
  role: 'user',
  state: 'active',
  last_login: '2026-11-02T10:00:00Z',
  sign_in_check: { state: 'not_checked', at: null },
  used: 71_400_000_000,
  limit: null,
  ...over,
});

const DEFAULT_QUOTA = 100_000_000_000;

const USERS = {
  default_quota_bytes: DEFAULT_QUOTA,
  shared_free_bytes: null,
  items: [
    user(ME, { role: 'admin' }),
    user(OTHER),
    user(OFF, { state: 'disabled' }),
    user(GONE, { state: 'deleting' }),
  ],
};

const USERS_URL = 'GET /api/v1/admin/users';

function serve(over: Record<string, Reply> = {}) {
  return stubServer({
    'GET /api/v1/accounts/me': json(accountView('admin')),
    'GET /api/v1/accounts/me/quota': json({
      limit_bytes: null,
      effective_limit: 1,
      used: 0,
      reserved: 0,
      shared_free: null,
    }),
    'GET /api/v1/devices': json({ items: [] }),
    'GET /api/v1/sessions': json({ items: [] }),
    'GET /api/v1/auth/providers': json({ providers: [], setup_required: false }),
    [USERS_URL]: json(USERS),
    'GET /api/v1/admin/space-limits': json({ items: [], main_disk_bytes: 1.8e12 }),
    'GET /api/v1/admin/data-servers': json({ items: [] }),
    ...over,
  });
}

const TEAM = '0190aaaa-0000-7000-8000-0000000000f1';
const FOLDER = '0190aaaa-0000-7000-8000-0000000000f2';
const member = (id: string, role: 'viewer' | 'editor') => ({
  member_id: id,
  name: id === ME ? 'Marta Hryn' : 'Daria Koval',
  joined_at: null,
  role,
  created_at: '2026-12-22T10:00:00Z',
});
const team = (members: ReturnType<typeof member>[]) => ({
  id: TEAM,
  name: 'Family',
  folder_id: FOLDER,
  created_at: '2026-12-22T10:00:00Z',
  members,
});
const TEAMS = 'GET /api/v1/admin/teams';
const MEMBER = `/api/v1/admin/teams/${TEAM}/members/${OTHER}`;

beforeEach(() => {
  session.status = 'ready';
  session.account = accountView('admin');
  navigate('/admin?tab=teams', { replace: true });
});
afterEach(() => vi.unstubAllGlobals());

describe('teams (AZ-4736)', () => {
  it('creates a team with the name typed and lists it', async () => {
    // Arrange
    const { calls } = serve({
      [TEAMS]: json({ items: [] }),
      'POST /api/v1/admin/teams': json(team([]), 201),
    });
    render(AdminPage);

    // Act
    await userEvent.type(await screen.findByLabelText('Team name'), ' Family ');
    await userEvent.click(screen.getByRole('button', { name: 'Create team' }));

    // Assert
    expect(await screen.findByRole('heading', { name: 'Family' })).toBeInTheDocument();
    const posted = calls.find((call) => call.method === 'POST');
    expect(posted?.body).toEqual({ name: 'Family' });
  });

  it('adds an active person who is not in the team, as editor, then shows the team as read again', async () => {
    // Arrange
    let added = false;
    const { calls } = serve({
      [TEAMS]: () =>
        json({
          items: [
            team(added ? [member(ME, 'editor'), member(OTHER, 'editor')] : [member(ME, 'editor')]),
          ],
        }),
      [`PUT ${MEMBER}`]: () => {
        added = true;
        return new Response(null, { status: 204 });
      },
    });
    render(AdminPage);

    // Act
    const picker = await screen.findByLabelText('Add a person');
    const choices = within(picker)
      .getAllByRole('option')
      .map((option) => option.textContent);
    await userEvent.selectOptions(picker, OTHER);
    await userEvent.click(screen.getByRole('button', { name: 'Add' }));

    // Assert
    expect(choices).toEqual(['Choose a person', 'Daria Koval']);
    const put = calls.find((call) => call.method === 'PUT');
    expect([put?.url.pathname, put?.body]).toEqual([MEMBER, { role: 'editor' }]);
    expect(
      await screen.findByRole('button', { name: 'Remove Daria Koval from Family' }),
    ).toBeInTheDocument();
  });

  it('removes a person and deletes the team only after the confirmation', async () => {
    // Arrange
    const { calls } = serve({
      [TEAMS]: json({ items: [team([member(OTHER, 'viewer')])] }),
      [`DELETE ${MEMBER}`]: () => new Response(null, { status: 204 }),
      [`DELETE /api/v1/admin/teams/${TEAM}`]: () => new Response(null, { status: 204 }),
    });
    render(AdminPage);

    // Act
    await userEvent.click(
      await screen.findByRole('button', { name: 'Remove Daria Koval from Family' }),
    );
    await userEvent.click(screen.getByRole('button', { name: 'Delete team' }));
    const before = calls.filter((call) => call.method === 'DELETE').length;
    await userEvent.click(screen.getByRole('button', { name: 'Delete team and its files' }));

    // Assert
    expect(before).toBe(1);
    expect(
      calls.filter((call) => call.method === 'DELETE').map((call) => call.url.pathname),
    ).toEqual([MEMBER, `/api/v1/admin/teams/${TEAM}`]);
    expect(screen.queryByRole('heading', { name: 'Family' })).not.toBeInTheDocument();
  });
});
