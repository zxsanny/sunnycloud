import { randomBytes } from 'node:crypto';
import { request, type Page } from '@playwright/test';
import { createCtl } from './ctl.mjs';
import { settings } from './env';

export type Ctl = ReturnType<typeof createCtl>;

const READY_SECONDS = 90;
const PURGE_SECONDS = 90;
const PURGE_POLL_MS = 2000;
/** The mock identity provider's subject names: letters, digits and dashes, at most 40 (tests/mocks/idp). */
const HINT_PATTERN = /^[a-z0-9-]{1,40}$/;

/** The install back at the golden snapshot (no accounts), ready for requests. */
export async function restoreGolden(ctl: Ctl): Promise<void> {
  await ctl.call('db-restore', { snapshot: 'golden' });
  const [status, body] = await ctl.waitReady(READY_SECONDS);
  if (status !== 200)
    throw new Error(`the stack is not ready after the restore: ${JSON.stringify(body)}`);
}

/**
 * The first admin, signed in without a browser as the consumer does (stackkit.Browser.sign_in): login attempt with
 * the setup token, the provider step with a `login_hint`, the callback. Returns the admin's account id.
 */
export async function bootstrapAdmin(ctl: Ctl, subject = 'alice'): Promise<string> {
  const setupToken = await ctl.operatorToken('admin', 'setup-token');
  const api = await request.newContext({ baseURL: settings.baseUrl });
  try {
    const started = await api.post('/api/v1/auth/login-attempts', {
      data: { provider: 'oidc', return_to: '/', client_kind: 'web', setup_token: setupToken },
    });
    if (started.status() !== 201)
      throw new Error(`login-attempts answered ${started.status()}: ${await started.text()}`);
    const { authorization_url: authorizationUrl } = (await started.json()) as {
      authorization_url: string;
    };
    const consent = await api.get(withHint(authorizationUrl, subject), { maxRedirects: 0 });
    const callback = consent.headers()['location'];
    if (consent.status() !== 302 || !callback)
      throw new Error(`the identity provider answered ${consent.status()}`);
    const landed = await api.get(callback, { maxRedirects: 0 });
    if (landed.status() !== 302) throw new Error(`the callback answered ${landed.status()}`);
    const me = await api.get('/api/v1/accounts/me');
    if (me.status() !== 200) throw new Error(`the admin is not signed in: ${me.status()}`);
    return ((await me.json()) as { id: string }).id;
  } finally {
    await api.dispose();
  }
}

export function withHint(authorizationUrl: string, subject: string): string {
  if (!HINT_PATTERN.test(subject))
    throw new Error(`not a mock identity provider subject: ${subject}`);
  const url = new URL(authorizationUrl);
  url.searchParams.set('login_hint', subject);
  return url.toString();
}

/** A new identity for one test: the mock provider makes a verified user of any unknown plain name. */
export function freshSubject(engine: string): string {
  return `w-${engine}-${randomBytes(5).toString('hex')}`.slice(0, 40);
}

export async function createInvite(ctl: Ctl, adminId: string): Promise<string> {
  return ctl.operatorToken('admin', 'invite', '--admin', adminId, 'create');
}

/**
 * The browser's sign-in by invite: the invite page, the provider button, the mock provider's step (its subject given
 * as `login_hint`, the user's input at a provider that has no form), and the landing on the files page.
 */
export async function signInByInvite(
  page: Page,
  inviteToken: string,
  subject: string,
): Promise<string> {
  const authorize = (url: URL) => url.href.startsWith(`${settings.idpUrl}/authorize?`);
  await page
    .context()
    .route(authorize, (route) => route.continue({ url: withHint(route.request().url(), subject) }));
  try {
    await page.goto(`/invite#${inviteToken}`);
    await page
      .getByRole('region', { name: 'Sign-in options' })
      .getByRole('button', { name: /^Continue with/ })
      .first()
      .click();
    await page.waitForURL(
      (url) => url.origin === new URL(settings.baseUrl).origin && url.pathname === '/',
    );
  } finally {
    await page.context().unroute(authorize);
  }
  const me = await page.request.get('/api/v1/accounts/me');
  if (me.status() !== 200) throw new Error(`the invitee is not signed in: ${me.status()}`);
  return ((await me.json()) as { id: string }).id;
}

export interface ListedAccount {
  id: string;
  state: string;
}

/** The accounts `admin user list` prints (`- account: <id>, ..., state: <state>, ...`, one per line). */
export async function listAccounts(ctl: Ctl): Promise<ListedAccount[]> {
  const result = await ctl.operator('admin', 'user', 'list');
  if (result.exit_code !== 0)
    throw new Error(`admin user list: exit ${result.exit_code}: ${result.stderr}`);
  return (result.stdout as string)
    .split('\n')
    .map((line: string) => /account: ([0-9a-f-]{36})\b.*\bstate: ([a-z_]+)/.exec(line))
    .filter((m): m is RegExpExecArray => m !== null)
    .map((m) => ({ id: m[1] as string, state: m[2] as string }));
}

/** The ids `admin user list` prints. */
export async function listedAccounts(ctl: Ctl): Promise<string[]> {
  return (await listAccounts(ctl)).map((a) => a.id);
}

/**
 * Purges every listed account except `keep` that is still active (one whose deletion is already pending is left to
 * the purger) and returns the ids it asked to delete.
 */
export async function purgeActiveExcept(ctl: Ctl, keep: Set<string>): Promise<string[]> {
  const strays = (await listAccounts(ctl)).filter((a) => !keep.has(a.id) && a.state === 'active');
  for (const stray of strays) await purgeAccount(ctl, stray.id);
  return strays.map((a) => a.id);
}

/** Teardown of a test's account: the operator's deletion (`admin user delete --yes`), never the account's own route. */
export async function purgeAccount(ctl: Ctl, accountId: string): Promise<void> {
  const result = await ctl.operator('admin', 'user', 'delete', accountId, '--yes');
  // An account the test had deleted itself may already be erased by the purger: the end state teardown wants.
  if (result.exit_code === 2 && result.stderr.includes('error: no such account')) return;
  if (result.exit_code !== 0)
    throw new Error(`admin user delete ${accountId}: exit ${result.exit_code}: ${result.stderr}`);
}

/** Polls the operator's account list until none of `ids` is in it; returns the ids still listed at the deadline. */
export async function waitPurged(
  ctl: Ctl,
  ids: string[],
  seconds = PURGE_SECONDS,
): Promise<string[]> {
  const deadline = Date.now() + seconds * 1000;
  for (;;) {
    const listed = new Set(await listedAccounts(ctl));
    const left = ids.filter((id) => listed.has(id));
    if (left.length === 0 || Date.now() >= deadline) return left;
    await new Promise((resolve) => setTimeout(resolve, PURGE_POLL_MS));
  }
}
