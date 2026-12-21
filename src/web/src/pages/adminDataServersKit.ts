import { vi, beforeEach, afterEach } from 'vitest';
import { json, stubServer, type Reply } from '../../tests/support/http';
import { navigate } from '$lib/router';
import { session } from '$lib/session';

export const ME = '0190aaaa-0000-7000-8000-0000000000aa';
export const GARAGE = '0190bbbb-0000-7000-8000-000000000001';
export const OFFICE = '0190bbbb-0000-7000-8000-000000000002';
export const NEW = '0190bbbb-0000-7000-8000-000000000003';
export const OLD = '0190bbbb-0000-7000-8000-000000000004';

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
});

export const dataServer = (id: string, name: string, over: Record<string, unknown> = {}) => ({
  id,
  name,
  state: 'enrolled',
  added_at: '2026-12-01T09:00:00Z',
  enrolled_at: '2026-12-01T10:00:00Z',
  last_contact_at: '2026-12-05T10:30:00Z',
  confirmed_key_ids: [1, 2],
  needs_new_enrolment: false,
  ...over,
});

export const LIST_URL = 'GET /api/v1/admin/data-servers';
/** The gate the tab reads when it opens: of the newest key of the main server's ring. */
export const NEWEST_URL = 'GET /api/v1/admin/master-keys/newest/data-server-gate';
export const gateUrl = (key: number) => `GET /api/v1/admin/master-keys/${key}/data-server-gate`;
export const overrideUrl = (key: number) =>
  `PUT /api/v1/admin/master-keys/${key}/data-server-gate-override`;
export const gate = (key: number, missing: string[], overridden = false) => ({
  key_id: key,
  missing,
  overridden,
  may_become_current: missing.length === 0 || overridden,
});

export function serve(over: Record<string, Reply> = {}) {
  return stubServer({
    'GET /api/v1/accounts/me': json(accountView('admin')),
    'GET /api/v1/accounts/me/quota': json({
      limit_bytes: null,
      effective_limit: 1,
      used: 0,
      reserved: 0,
      shared_free: null,
    }),
    'GET /api/v1/auth/providers': json({ providers: [], setup_required: false }),
    'GET /api/v1/admin/users': json({
      default_quota_bytes: 1,
      shared_free_bytes: null,
      space_limit_bytes: null,
      items: [],
    }),
    ...over,
  });
}

/** Registers the per-test setup of every data server page test: an admin session on the tab, and the stubbed fetch and spies restored after. */
export function useAdminSession() {
  beforeEach(() => {
    session.status = 'ready';
    session.account = accountView('admin');
    navigate('/admin?tab=data-servers', { replace: true });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });
}
