// AZ-3937's browser legs on the web harness (AZ-3950): the account page against the real stack. Devices, phone and
// browser sessions are made the way their clients make them (the device grant of RFC 8628, a native sign-in with PKCE
// and its code exchange, plain web sign-ins); every expected value is read from the server's own views.
import { createHash, randomBytes } from 'node:crypto';
import { request, type APIRequestContext, type Locator, type Page } from '@playwright/test';
import { formatBytes } from '../../src/lib/format/bytes';
import { formatDate } from '../../src/lib/format/date';
import { listAccounts, withHint } from './harness/accounts';
import { settings } from './harness/env';
import { expect, origin, test } from './harness/fixtures';

/** The subject the global setup signs the first admin in with (harness/accounts.ts `bootstrapAdmin`). */
const ADMIN_SUBJECT = 'alice';
const WRITE = { Origin: origin };
const DELETION_MINUTES = 15;
const DEADLINE = new Intl.DateTimeFormat('en-GB', { dateStyle: 'medium', timeStyle: 'short' });

interface AccountView {
  id: string;
  display_name: string;
  role: 'user' | 'admin';
  identities: { provider: string; email?: string | null; last_login_at: string | null }[];
  quota: QuotaView;
}
interface QuotaView {
  limit_bytes: number | null;
  effective_limit: number;
  used: number;
  reserved: number;
}
interface DeviceItem {
  id: string;
  name: string;
  platform: string;
  created_at: string;
  last_seen_at: string | null;
}
interface SessionItem {
  id: string;
  label: string;
  client_kind: 'web' | 'android' | 'ios';
  ip: string | null;
  current: boolean;
  created_at: string;
}

async function serverJson<T>(page: Page, path: string): Promise<T> {
  const answer = await page.request.get(path);
  expect(answer.status(), `GET ${path}`).toBe(200);
  return (await answer.json()) as T;
}

/** A client of its own: a request context with no cookie of the page. */
async function asOtherClient<T>(run: (api: APIRequestContext) => Promise<T>): Promise<T> {
  const api = await request.newContext({ baseURL: settings.baseUrl });
  try {
    return await run(api);
  } finally {
    await api.dispose();
  }
}

/** The mock provider's step as `subject`, then the callback; returns where the callback redirects. */
async function providerStep(
  api: APIRequestContext,
  authorizationUrl: string,
  subject: string,
): Promise<string> {
  const consent = await api.get(withHint(authorizationUrl, subject), { maxRedirects: 0 });
  const callback = consent.headers()['location'];
  expect(consent.status(), 'the identity provider answered').toBe(302);
  if (!callback) throw new Error('the identity provider sent no callback address');
  const landed = await api.get(callback, { maxRedirects: 0 });
  expect(landed.status(), 'the callback answered').toBe(302);
  return landed.headers()['location'] ?? '';
}

/** A sign-in of an existing identity by the API, as a client of `clientKind` does it; returns the final redirect. */
async function signInByApi(
  api: APIRequestContext,
  subject: string,
  clientKind: 'web' | 'android',
  codeChallenge?: string,
): Promise<string> {
  const started = await api.post('/api/v1/auth/login-attempts', {
    data: {
      provider: 'oidc',
      return_to: clientKind === 'web' ? '/' : '/mobile-done',
      client_kind: clientKind,
      ...(codeChallenge ? { code_challenge: codeChallenge } : {}),
    },
  });
  expect(started.status(), await started.text()).toBe(201);
  const { authorization_url: url } = (await started.json()) as { authorization_url: string };
  return providerStep(api, url, subject);
}

/** Another browser signed in as `subject`: one more web session of the account. */
async function seedBrowserSession(subject: string): Promise<void> {
  await asOtherClient(async (api) => {
    await signInByApi(api, subject, 'web');
    expect((await api.get('/api/v1/accounts/me')).status()).toBe(200);
  });
}

/** The Android app's sign-in: PKCE, the provider step, the mobile code exchange (an `android` session). */
async function seedPhoneSession(subject: string): Promise<void> {
  const verifier = randomBytes(48).toString('base64url');
  const challenge = createHash('sha256').update(verifier).digest('base64url');
  await asOtherClient(async (api) => {
    const landed = await signInByApi(api, subject, 'android', challenge);
    const code = new URL(landed, origin).searchParams.get('code');
    expect(code, `the mobile sign-in landed on ${landed}`).toBeTruthy();
    const exchanged = await api.post('/api/v1/auth/mobile-code-exchanges', {
      data: { code, code_verifier: verifier },
    });
    expect(exchanged.status(), await exchanged.text()).toBe(200);
  });
}

/** A desktop device: the grant by the client, the approval by the signed-in page, the token poll. */
async function seedDevice(page: Page, name: string, platform: string): Promise<void> {
  await asOtherClient(async (api) => {
    const requested = await api.post('/api/v1/device-grants', {
      data: { device_name: name, platform },
    });
    expect(requested.status(), await requested.text()).toBe(200);
    const grant = (await requested.json()) as { device_code: string; user_code: string };
    const code = encodeURIComponent(grant.user_code);
    const { grant_id: grantId } = await serverJson<{ grant_id: string }>(
      page,
      `/api/v1/device-grants?user_code=${code}`,
    );
    const decided = await page.request.patch(`/api/v1/device-grants/${grantId}`, {
      data: { decision: 'approve' },
      headers: WRITE,
    });
    expect(decided.status(), await decided.text()).toBe(204);
    const token = await api.post('/api/v1/device-tokens', {
      data: { device_code: grant.device_code },
    });
    expect(token.status(), await token.text()).toBe(200);
  });
}

/** The page's browser signed in as an existing identity, without the sign-in page (its cookies land in the context). */
async function signInPageByApi(page: Page, subject: string): Promise<void> {
  await signInByApi(page.request, subject, 'web');
  expect((await page.request.get('/api/v1/accounts/me')).status()).toBe(200);
}

/** A link attempt started with the page's session, then the provider step in the page; it lands on `/account`. */
async function linkInPage(page: Page, subject: string): Promise<void> {
  const started = await page.request.post('/api/v1/identity-link-attempts', {
    data: { provider: 'oidc' },
    headers: WRITE,
  });
  expect(started.status(), await started.text()).toBe(200);
  const { authorization_url: url } = (await started.json()) as { authorization_url: string };
  await page.goto(withHint(url, subject));
  await page.waitForURL((at) => at.origin === origin && at.pathname === '/account');
}

// The page's own sections, inside `main`: the shell's sidebar has a "Storage" region of its own.
const region = (page: Page, name: string) =>
  page.getByRole('main').getByRole('region', { name, exact: true });
const rowsOf = (page: Page, list: string): Locator =>
  page.getByRole('list', { name: list, exact: true }).getByRole('listitem');
const LAST_SEEN = /Never seen|Last seen /;
const CLOCK = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' });
const HOUR_MS = 3_600_000;

/**
 * The line the page shows for a provider, from the sign-in time the server sent: "never signed in" for an identity
 * that has not signed in yet (a fresh link, AC-5), else that time on the clock after "today", or "yesterday" for a
 * case that ran across midnight. Fixed words, not a copy of view.ts `lastSignInText`; a time must be this case's
 * (within the hour), or the day words would not hold.
 */
function signInLine(iso: string | null): RegExp {
  if (iso === null) return /never signed in/;
  const at = new Date(iso);
  expect(Date.now() - at.getTime(), `${iso} is a sign-in of this case`).toBeLessThan(HOUR_MS);
  return new RegExp(`last sign-in (today|yesterday), ${CLOCK.format(at)}`);
}

test('AC-1, AC-2: profile, storage, devices and sessions show what the server views hold', async ({
  page,
  account,
}) => {
  // Arrange: 2 desktop devices, 1 Android session and 3 browser sessions (this one and 2 more)
  await account.signIn(page);
  await seedDevice(page, 'e2e-desk-linux', 'linux');
  await seedDevice(page, 'e2e-desk-windows', 'windows');
  await seedPhoneSession(account.subject);
  await seedBrowserSession(account.subject);
  await seedBrowserSession(account.subject);
  const me = await serverJson<AccountView>(page, '/api/v1/accounts/me');
  const quota = await serverJson<QuotaView>(page, '/api/v1/accounts/me/quota');
  const devices = (await serverJson<{ items: DeviceItem[] }>(page, '/api/v1/devices')).items;
  const sessions = (await serverJson<{ items: SessionItem[] }>(page, '/api/v1/sessions')).items;
  const providers = await serverJson<{ providers: { key: string; display_name: string }[] }>(
    page,
    '/api/v1/auth/providers',
  );

  // Act
  await page.goto('/account');

  // Assert: profile
  const profile = region(page, 'Profile');
  await expect(page.getByTestId('profile-name')).toContainText(me.display_name);
  await expect(
    profile.getByText(me.role === 'admin' ? 'Admin' : 'Member', { exact: true }),
  ).toBeVisible();
  const names = me.identities.map(
    (identity) =>
      providers.providers.find((provider) => provider.key === identity.provider)?.display_name ??
      identity.provider,
  );
  // Each row is the provider's initials (hidden from assistive tech), its name and its last sign-in.
  const linkedRows = profile.getByRole('list', { name: 'Linked providers' }).getByRole('listitem');
  await expect(linkedRows).toContainText(names);
  expect(me.identities.map((identity) => identity.last_login_at)).not.toContain(null);
  await expect(linkedRows).toContainText(
    me.identities.map((identity) => signInLine(identity.last_login_at)),
  );
  const emails = me.identities.flatMap((identity) => (identity.email ? [identity.email] : []));
  if (emails.length === 0)
    await expect(profile.getByText('No email from your sign-in provider')).toBeVisible();
  for (const email of emails)
    await expect(profile.getByText(email, { exact: true }).locator('..')).toContainText('Verified');

  // Assert: storage, from the quota view (which the account view repeats)
  expect(me.quota).toEqual(quota);
  const storage = region(page, 'Storage');
  await expect(storage).toContainText(formatBytes(quota.used));
  await expect(storage).toContainText(`of ${formatBytes(quota.effective_limit)} used`);
  await expect(storage.getByText('Reserved for uploads in progress').locator('..')).toContainText(
    formatBytes(quota.reserved),
  );
  const mark = quota.limit_bytes === null ? ' · server default' : '';
  await expect(
    storage.getByText(`${formatBytes(quota.effective_limit)}${mark}`, { exact: true }),
  ).toBeVisible();

  // Assert: one Devices list, desktop devices then the phone session, in the server's order
  const phones = sessions.filter((item) => item.client_kind !== 'web');
  expect([devices.length, phones.length]).toEqual([2, 1]);
  const deviceRows = rowsOf(page, 'Devices');
  await expect(deviceRows).toHaveCount(3);
  for (const [index, device] of devices.entries()) {
    const row = deviceRows.nth(index);
    await expect(row).toContainText(device.name);
    await expect(row).toContainText(
      `Desktop app · ${device.platform} · added ${formatDate(device.created_at)}`,
    );
    await expect(row).toContainText(LAST_SEEN);
  }
  const phoneRow = deviceRows.nth(2);
  await expect(phoneRow).toContainText(phones[0]!.label);
  await expect(phoneRow).toContainText(
    `Android app · signed in ${formatDate(phones[0]!.created_at)}`,
  );
  await expect(phoneRow).toContainText(LAST_SEEN);

  // Assert: the browser sessions, this one marked and without Revoke
  const browsers = sessions.filter((item) => item.client_kind === 'web');
  expect(browsers.filter((item) => item.current)).toHaveLength(1);
  const browserRows = rowsOf(page, 'Browser sessions');
  await expect(browserRows).toHaveCount(3);
  for (const [index, item] of browsers.entries()) {
    const row = browserRows.nth(index);
    await expect(row).toContainText(item.label);
    await expect(row).toContainText(
      `Signed in ${formatDate(item.created_at)}${item.ip ? ` · ${item.ip}` : ''}`,
    );
    await expect(row.getByTestId('current-chip')).toHaveCount(item.current ? 1 : 0);
    await expect(row.getByRole('button', { name: /^Revoke / })).toHaveCount(item.current ? 0 : 1);
  }
});

test('AC-3: Revoke then Cancel sends nothing; a confirmed revoke is one call and removes the row; a refused one keeps it', async ({
  page,
  account,
  logs,
}) => {
  // Arrange: two devices; the second is revoked by another client first, so its revoke from the page is refused
  await account.signIn(page);
  await seedDevice(page, 'e2e-revoke-gone', 'linux');
  await seedDevice(page, 'e2e-revoke-stale', 'macos');
  const devices = (await serverJson<{ items: DeviceItem[] }>(page, '/api/v1/devices')).items;
  const gone = devices.find((device) => device.name === 'e2e-revoke-gone')!;
  const stale = devices.find((device) => device.name === 'e2e-revoke-stale')!;
  await page.goto('/account');
  const goneRow = rowsOf(page, 'Devices').filter({ hasText: gone.name });
  const staleRow = rowsOf(page, 'Devices').filter({ hasText: stale.name });
  await expect(staleRow).toBeVisible();
  const revokesOf = (id: string) =>
    logs.net.filter((e) => e.method === 'DELETE' && e.url.pathname === `/api/v1/devices/${id}`);

  // Act: Revoke, Cancel
  await goneRow.getByRole('button', { name: `Revoke ${gone.name}`, exact: true }).click();
  await goneRow.getByRole('button', { name: 'Cancel', exact: true }).click();
  const afterCancel = revokesOf(gone.id).length;

  // Act: Revoke, confirm
  await goneRow.getByRole('button', { name: `Revoke ${gone.name}`, exact: true }).click();
  const revoked = page.waitForResponse(
    (r) => r.request().method() === 'DELETE' && r.url().endsWith(`/api/v1/devices/${gone.id}`),
  );
  await goneRow.getByRole('button', { name: 'Revoke device', exact: true }).click();
  const revokedAnswer = await revoked;
  await expect(goneRow).toHaveCount(0);

  // Act: the stale device, already revoked elsewhere
  const elsewhere = await page.request.delete(`/api/v1/devices/${stale.id}`, { headers: WRITE });
  expect(elsewhere.status()).toBe(204);
  await staleRow.getByRole('button', { name: `Revoke ${stale.name}`, exact: true }).click();
  const refused = page.waitForResponse(
    (r) => r.request().method() === 'DELETE' && r.url().endsWith(`/api/v1/devices/${stale.id}`),
  );
  await staleRow.getByRole('button', { name: 'Revoke device', exact: true }).click();
  const refusedAnswer = await refused;

  // Assert
  expect(afterCancel).toBe(0);
  expect(revokedAnswer.status()).toBe(204);
  expect(revokesOf(gone.id)).toHaveLength(1);
  const listed = (await serverJson<{ items: DeviceItem[] }>(page, '/api/v1/devices')).items;
  expect(listed.map((device) => device.id)).not.toContain(gone.id);
  const problem = (await refusedAnswer.json()) as { title?: string };
  expect(refusedAnswer.status(), 'a device that is already revoked').toBe(404);
  await expect(staleRow).toBeVisible();
  await expect(staleRow.getByTestId('revoke-error')).toContainText(
    problem.title ?? 'The server refused the request.',
  );
});

test('AC-4: Sign out revokes this browser session and shows the sign-in page; going back shows no account data', async ({
  page,
  account,
}) => {
  // Arrange: a new account has no apps, so the devices section is in its empty state (AC-7)
  await account.signIn(page);
  await page.goto('/account');
  await expect(page.getByTestId('profile-name')).toBeVisible();
  await expect(page.getByText('No apps signed in yet')).toBeVisible();
  const held = await page.context().cookies(origin);

  // Act
  await region(page, 'Sign out and delete')
    .getByRole('button', { name: 'Sign out', exact: true })
    .click();
  await expect(page.getByRole('heading', { name: 'Sign in to sunnycloud' })).toBeVisible();
  await page.goBack();

  // Assert
  await expect(page).toHaveURL(/\/login(\?|$)/);
  await expect(page.getByRole('heading', { name: 'Sign in to sunnycloud' })).toBeVisible();
  await expect(page.getByTestId('profile-name')).toHaveCount(0);
  expect((await page.request.get('/api/v1/accounts/me')).status()).toBe(401);
  const replay = await request.newContext({
    baseURL: settings.baseUrl,
    storageState: { cookies: held, origins: [] },
  });
  try {
    // The browser no longer sends it (the sign-out answer expired it); a replay of it is refused once the api's
    // session cache (`session_cache_ttl`, 2 s by default) sees the revocation.
    await expect
      .poll(async () => (await replay.get('/api/v1/accounts/me')).status(), {
        message: 'the old session cookie',
        timeout: 15_000,
      })
      .toBe(401);
  } finally {
    await replay.dispose();
  }
});

test('AC-5: the provider step links a second identity; an identity of another account is refused and links nothing', async ({
  page,
  account,
}) => {
  // Arrange: the stack has one provider (the mock OIDC one), so the page offers no other provider to start a link
  // with; the link attempt is started by the API call the page's button makes, and the provider step runs in the page
  await account.signIn(page);
  const listed = await serverJson<{ providers: { key: string }[] }>(page, '/api/v1/auth/providers');
  expect(listed.providers.map((provider) => provider.key)).toEqual(['oidc']);
  await page.goto('/account');
  await region(page, 'Profile').getByRole('button', { name: 'Link another provider' }).click();
  await expect(
    page.getByText('Every sign-in option your administrator enabled is already linked.'),
  ).toBeVisible();
  const linkedRows = region(page, 'Profile')
    .getByRole('list', { name: 'Linked providers' })
    .getByRole('listitem');

  // Act: a new identity of the mock provider
  await linkInPage(page, `${account.subject}-l`);
  await expect(page.getByText('Provider linked.', { exact: true })).toBeVisible();
  await expect(linkedRows).toHaveCount(2);
  const afterLink = await serverJson<AccountView>(page, '/api/v1/accounts/me');

  // Act: the first admin's identity, which another account owns
  await linkInPage(page, ADMIN_SUBJECT);

  // Assert
  expect(afterLink.identities).toHaveLength(2);
  await expect(
    page.getByText('That sign-in belongs to another account.', { exact: true }),
  ).toBeVisible();
  await expect(linkedRows).toHaveCount(2);
  const afterTaken = await serverJson<AccountView>(page, '/api/v1/accounts/me');
  expect(afterTaken.identities).toEqual(afterLink.identities);
  await expect(linkedRows).toContainText(
    afterTaken.identities.map((identity) => signInLine(identity.last_login_at)),
  );
  await expect(page).toHaveURL(`${origin}/account`);
});

test('AC-6: a member request is accepted with the deadline text and signs the user out', async ({
  page,
  account,
  harness,
}) => {
  // Arrange
  const id = await account.signIn(page);
  await page.goto('/account');
  const leave = region(page, 'Sign out and delete');
  await leave.getByRole('button', { name: 'Delete account…' }).click();
  await expect(leave.getByTestId('account-id')).toHaveText(id);
  await leave.getByLabel('Account ID', { exact: true }).fill(id);
  const requested = page.waitForResponse(
    (r) => r.request().method() === 'DELETE' && r.url().endsWith('/api/v1/accounts/me'),
  );
  const sentAt = Date.now();

  // Act
  await leave.getByRole('button', { name: 'Delete my account', exact: true }).click();
  const answer = await requested;

  // Assert
  expect(answer.status()).toBe(202);
  const { deadline } = (await answer.json()) as { deadline: string };
  const minutes = (Date.parse(deadline) - sentAt) / 60_000;
  expect(minutes).toBeGreaterThan(DELETION_MINUTES - 2);
  expect(minutes).toBeLessThan(DELETION_MINUTES + 2);
  await expect(page.getByText('Account deletion requested.')).toBeVisible();
  await expect(page.getByText(`removed by ${DEADLINE.format(new Date(deadline))}`)).toBeVisible();
  // The server revokes the sessions in the request; the api's session cache (`session_cache_ttl`, 2 s by default)
  // may serve the old answer that long.
  await expect
    .poll(async () => (await page.request.get('/api/v1/accounts/me')).status(), { timeout: 15_000 })
    .toBe(401);
  // `deleting` until the purger's next pass (every 8 s on the test stack) erases it; an erased account is not listed.
  const state = (await listAccounts(harness.ctl)).find((listed) => listed.id === id)?.state;
  expect(['deleting', undefined]).toContain(state);
});

test('AC-6: the last active admin gets the server refusal inline and nothing changes', async ({
  page,
  harness,
}) => {
  // Arrange: the first admin of the global setup, the install's only admin, in this browser
  await signInPageByApi(page, ADMIN_SUBJECT);
  await page.goto('/account');
  const leave = region(page, 'Sign out and delete');
  await leave.getByRole('button', { name: 'Delete account…' }).click();
  await leave.getByLabel('Account ID', { exact: true }).fill(harness.state.adminId);
  const requested = page.waitForResponse(
    (r) => r.request().method() === 'DELETE' && r.url().endsWith('/api/v1/accounts/me'),
  );

  // Act
  await leave.getByRole('button', { name: 'Delete my account', exact: true }).click();
  const answer = await requested;

  // Assert
  expect(answer.status()).toBe(409);
  const problem = (await answer.json()) as { title: string };
  await expect(leave.getByTestId('deletion-refusal')).toContainText(problem.title);
  await expect(page.getByText('Account deletion requested.')).toHaveCount(0);
  expect((await page.request.get('/api/v1/accounts/me')).status()).toBe(200);
  const state = (await listAccounts(harness.ctl)).find(
    (listed) => listed.id === harness.state.adminId,
  )?.state;
  expect(state).toBe('active');
});
