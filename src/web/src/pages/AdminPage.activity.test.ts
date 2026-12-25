import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { json, problem, stubServer, type Reply } from '../../tests/support/http';
import { navigate } from '$lib/router';
import { session } from '$lib/session';
import AdminPage from './AdminPage.svelte';

const ME = '0190aaaa-0000-7000-8000-0000000000aa';
const BORIS = '0190aaaa-0000-7000-8000-0000000000bb';
const ACTIVITY = 'GET /api/v1/admin/activity';

const account = {
  id: ME,
  display_name: 'Anna',
  role: 'admin' as const,
  identities: [],
  quota: { limit_bytes: null, effective_limit: 1, used: 0, reserved: 0, shared_free: null },
  root_node_id: ME,
  activity_kept_days: 365,
};
const user = (id: string, display_name: string, role: string) => ({
  id,
  display_name,
  role,
  state: 'active',
  last_login: null,
  sign_in_check: { state: 'not_checked', at: null },
  used: 0,
  limit: null,
});
const entry = (id: number, name: string) => ({
  id,
  at: '2026-12-25T10:00:00Z',
  event: 'sign_in',
  by: { id: BORIS, name },
  about: null,
  member: null,
  codes: { action: 'session_started' },
  count: null,
  address: null,
});

function serve(over: Record<string, Reply> = {}) {
  return stubServer({
    'GET /api/v1/accounts/me/quota': json(account.quota),
    'GET /api/v1/admin/users': json({
      default_quota_bytes: null,
      shared_free_bytes: null,
      items: [user(ME, 'Anna', 'admin'), user(BORIS, 'Boris', 'user')],
    }),
    ...over,
  });
}

beforeEach(() => {
  session.status = 'ready';
  session.account = account;
});
afterEach(() => vi.unstubAllGlobals());

it('lists the activity, adds the older page and asks again when a filter changes', async () => {
  // Arrange
  navigate('/admin?tab=activity', { replace: true });
  const { calls } = serve({
    [ACTIVITY]: () =>
      calls.at(-1)?.url.searchParams.has('before')
        ? json({ items: [entry(1, 'Older')], next: null })
        : json({ items: [entry(2, 'Newer')], next: 2 }),
  });
  render(AdminPage);
  const list = await screen.findByRole('list', { name: 'Activity, newest first' });

  // Act
  await userEvent.click(screen.getByRole('button', { name: 'Show more' }));
  await within(list).findByText('Older signed in');
  const rows = within(list).getAllByRole('listitem').length;
  await userEvent.selectOptions(screen.getByLabelText('Person'), 'Boris');
  await userEvent.selectOptions(screen.getByLabelText('Kind'), 'Sharing and public links');

  // Assert
  expect(rows).toBe(2);
  expect(screen.getByText(/for the last 365 days/)).toBeInTheDocument();
  await waitFor(() => {
    const last = calls.filter((call) => call.url.pathname.endsWith('/activity')).at(-1);
    expect(last?.url.searchParams.toString()).toBe(`person=${BORIS}&kind=sharing`);
  });
});

it('deletes a person only after their name is typed, and never offers it for oneself', async () => {
  // Arrange
  navigate('/admin?tab=users', { replace: true });
  const { calls } = serve({
    [`DELETE /api/v1/admin/users/${BORIS}`]: json({ deadline: '2026-12-25T10:15:00Z' }, 202),
  });
  render(AdminPage);
  await userEvent.click(await screen.findByRole('button', { name: 'Delete Boris' }));
  const dialog = await screen.findByRole('dialog', { name: 'Delete Boris?' });
  const confirm = within(dialog).getByRole('button', { name: 'Delete person' });
  const deletions = () => calls.filter((call) => call.method === 'DELETE').length;

  // Act
  await userEvent.click(confirm);
  const early = deletions();
  await userEvent.type(within(dialog).getByLabelText('Type Boris to confirm'), 'Boris');
  await userEvent.click(confirm);

  // Assert
  expect(await screen.findByText('Removing data…')).toBeInTheDocument();
  expect(early).toBe(0);
  expect(deletions()).toBe(1);
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Delete Anna' })).not.toBeInTheDocument();
});

it('keeps the dialog open with the reason when the server refuses', async () => {
  // Arrange
  navigate('/admin?tab=users', { replace: true });
  serve({
    [`DELETE /api/v1/admin/users/${BORIS}`]: problem(409, 'last_admin'),
  });
  render(AdminPage);
  await userEvent.click(await screen.findByRole('button', { name: 'Delete Boris' }));
  const dialog = await screen.findByRole('dialog', { name: 'Delete Boris?' });

  // Act
  await userEvent.type(within(dialog).getByLabelText('Type Boris to confirm'), 'Boris');
  await userEvent.click(within(dialog).getByRole('button', { name: 'Delete person' }));

  // Assert
  expect(await within(dialog).findByText(/Boris was not deleted/)).toBeInTheDocument();
});
