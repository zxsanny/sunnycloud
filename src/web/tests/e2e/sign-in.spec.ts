// AZ-3936's browser cases: the signed-out sign-in page against the real stack with the mock provider. AC-1 (FT-P-62,
// FT-P-73 step 1), AC-2 (round trip), AC-3 and AC-4 (FT-N-20, FT-N-21), AC-6 (ST-16-4 redirect half), the invite half
// of AC-7 (ST-16-2) and the storage-blocked requirement. AC-5 and the setup-token half of AC-7 need an empty database:
// sign-in-first-run.spec.ts.
import { request, type APIRequestContext, type Page } from '@playwright/test';
import { freshSubject, listedAccounts, withHint } from './harness/accounts';
import type { Collectors, NetEntry } from './harness/collectors';
import { filesRegion } from './harness/app';
import { settings } from './harness/env';
import { expect, origin, test } from './harness/fixtures';

const CALLBACK = /^\/api\/v1\/auth\/providers\/[^/]+\/callback$/;
const ATTEMPTS = '/api/v1/auth/login-attempts';
/** The stack's first admin: the global setup signs this subject in with the setup token. */
const ADMIN_SUBJECT = 'alice';
/** An api variant with GitHub enabled next to generic OIDC (tests/api-variants/<name>.yml). */
const TWO_PROVIDER_VARIANT = 'github-oidc';
const HOSTILE_RETURNS = ['https://evil.test', '//evil.test', '/\\evil.test', 'javascript:alert(1)'];

/** Runs `act` with the mock provider answering as `subject` (its `login_hint`: the input of a provider with no form). */
async function asSubject<T>(page: Page, subject: string, act: () => Promise<T>): Promise<T> {
  const authorize = (url: URL) => url.href.startsWith(`${settings.idpUrl}/authorize?`);
  await page
    .context()
    .route(authorize, (route) => route.continue({ url: withHint(route.request().url(), subject) }));
  try {
    return await act();
  } finally {
    await page.context().unroute(authorize);
  }
}

function providerButtons(page: Page) {
  return page
    .getByRole('region', { name: 'Sign-in options' })
    .getByRole('button', { name: /^Continue with / });
}

/**
 * Opens `path`, runs `onPage` there, picks the provider (the stack enables only the mock provider) as `subject` and
 * waits until the browser has followed the callback's redirect. Returns the callback's `Location`, absolute.
 */
async function signInAt(
  page: Page,
  path: string,
  subject: string,
  onPage?: () => Promise<void>,
): Promise<string> {
  return asSubject(page, subject, async () => {
    const callback = page.waitForResponse((r) => {
      const url = new URL(r.url());
      return url.origin === origin && CALLBACK.test(url.pathname);
    });
    await page.goto(path);
    await onPage?.();
    await providerButtons(page).first().click();
    const answer = await callback;
    const location = new URL(answer.headers()['location'] ?? '', origin).href;
    await page.waitForURL(location);
    return location;
  });
}

/** The bodies of the page's login attempts, in order. */
function attemptBodies(logs: Collectors): Record<string, unknown>[] {
  return logs
    .apiRequests(origin)
    .filter((e) => e.method === 'POST' && e.url.pathname === ATTEMPTS)
    .map((e) => e.request.postDataJSON() as Record<string, unknown>);
}

/** A request URL as it goes on the wire: the fragment stays in the browser. */
function sentUrl(entry: NetEntry): string {
  const url = new URL(entry.request.url());
  url.hash = '';
  return url.href;
}

async function signedInId(page: Page): Promise<string | null> {
  const me = await page.request.get('/api/v1/accounts/me');
  return me.status() === 200 ? ((await me.json()) as { id: string }).id : null;
}

/** Everything the origin keeps in `localStorage`, `sessionStorage`, IndexedDB and Cache Storage, as one text. */
async function storageDump(page: Page): Promise<string> {
  return page.evaluate(async () => {
    const parts: string[] = [];
    for (const store of [localStorage, sessionStorage]) {
      for (let i = 0; i < store.length; i++) {
        const key = store.key(i) ?? '';
        parts.push(key, store.getItem(key) ?? '');
      }
    }
    const done = <T>(r: IDBRequest<T>) =>
      new Promise<T>((resolve, reject) => {
        r.onsuccess = () => resolve(r.result);
        r.onerror = () => reject(r.error);
      });
    for (const info of await indexedDB.databases()) {
      if (!info.name) continue;
      const db = await done(indexedDB.open(info.name));
      for (const name of Array.from(db.objectStoreNames))
        parts.push(
          name,
          JSON.stringify(await done(db.transaction(name).objectStore(name).getAll())),
        );
      db.close();
    }
    for (const key of await caches.keys()) {
      const cache = await caches.open(key);
      for (const req of await cache.keys()) {
        const answer = await cache.match(req);
        parts.push(req.url, answer ? await answer.text() : '');
      }
    }
    return parts.join('\n');
  });
}

/** The first admin signed in without a browser, for the admin routes (the account state change of AC-4). */
async function adminApi(expectedId: string): Promise<APIRequestContext> {
  const api = await request.newContext({ baseURL: settings.baseUrl });
  const started = await api.post(ATTEMPTS, {
    data: { provider: 'oidc', return_to: '/', client_kind: 'web' },
  });
  expect(started.status(), await started.text()).toBe(201);
  const { authorization_url: authorizationUrl } = (await started.json()) as {
    authorization_url: string;
  };
  const consent = await api.get(withHint(authorizationUrl, ADMIN_SUBJECT), { maxRedirects: 0 });
  expect(consent.status()).toBe(302);
  const landed = await api.get(consent.headers()['location'] ?? '', { maxRedirects: 0 });
  expect(landed.status()).toBe(302);
  const me = await api.get('/api/v1/accounts/me');
  expect(me.status()).toBe(200);
  expect(((await me.json()) as { id: string }).id, 'the harness admin').toBe(expectedId);
  return api;
}

async function setAccountState(api: APIRequestContext, id: string, state: string): Promise<void> {
  const changed = await api.patch(`/api/v1/admin/users/${id}`, {
    data: { state },
    headers: { Origin: origin },
  });
  expect(changed.status(), await changed.text()).toBe(204);
}

test.describe('AC-1 providers come from the API', () => {
  test('AC-1 (FT-P-62, one provider): the page shows exactly the provider the API lists', async ({
    page,
  }) => {
    // Arrange
    const listed = await page.request.get('/api/v1/auth/providers');
    const { providers } = (await listed.json()) as { providers: { display_name: string }[] };

    // Act
    await page.goto('/login');
    await expect(providerButtons(page).first()).toBeVisible();
    const shown = await providerButtons(page).allTextContents();

    // Assert
    expect(providers).toHaveLength(1);
    expect(shown.map((t) => t.replace(/^.*?Continue with /, '').trim())).toEqual(
      providers.map((p) => p.display_name),
    );
    await expect(page.getByText('Your administrator chose these sign-in options.')).toBeVisible();
  });

  test('AC-1 (FT-P-62, FT-P-73 step 1, two providers): GitHub and Google in the API order, no Apple or Facebook', async ({
    page,
    harness,
  }) => {
    test.setTimeout(360_000);
    // Arrange
    const set = await harness.ctl.tryCall('api-variant', { variant: TWO_PROVIDER_VARIANT });
    expect(set.status, JSON.stringify(set.body)).toBe(200);
    try {
      const listed = await page.request.get('/api/v1/auth/providers');
      const { providers } = (await listed.json()) as {
        providers: { key: string; display_name: string }[];
      };

      // Act
      await page.goto('/login');
      await expect(providerButtons(page)).toHaveCount(providers.length);
      const shown = await providerButtons(page).allTextContents();

      // Assert
      expect(providers.map((p) => p.key).sort()).toEqual(['github', 'oidc']);
      expect(shown.map((t) => t.replace(/^.*?Continue with /, '').trim())).toEqual(
        providers.map((p) => p.display_name),
      );
      await expect(page.getByRole('button', { name: /Apple|Facebook/ })).toHaveCount(0);
    } finally {
      await harness.ctl.call('api-variant', { variant: 'default' });
    }
  });
});

test('AC-2 sign-in round trip: an existing account lands signed in on the return path, the session is HttpOnly', async ({
  page,
  account,
  context,
  logs,
}) => {
  // Arrange
  await account.signIn(page);
  await context.clearCookies();

  // Act
  const landed = await signInAt(page, '/login?return=%2Ffiles%2Fx', account.subject);
  const documentCookie = await page.evaluate(() => document.cookie);

  // Assert
  expect(landed).toBe(`${origin}/files/x`);
  expect(attemptBodies(logs).at(-1)).toMatchObject({
    provider: 'oidc',
    return_to: '/files/x',
    client_kind: 'web',
  });
  expect(await signedInId(page)).toBe(account.id);
  const httpOnly = (await context.cookies()).filter((c) => c.httpOnly).map((c) => c.name);
  expect(httpOnly.length, 'the session is an HttpOnly cookie').toBeGreaterThan(0);
  for (const name of httpOnly) expect(documentCookie).not.toContain(`${name}=`);
});

test('AC-3 and AC-7 (FT-N-21, ST-16-2): the invite state, the token only in the attempt body, a second identity not invited', async ({
  page,
  account,
  context,
  harness,
  logs,
  engine,
}) => {
  // Arrange
  const before = new Set(await listedAccounts(harness.ctl));
  const invite = page.getByText('You have an invite.');

  let inviteText = '';

  // Act
  const landed = await signInAt(page, `/invite#${account.invite}`, account.subject, async () => {
    await invite.waitFor();
    // The banner's whole text: the bold lead and the sentence after it.
    inviteText = ((await invite.locator('xpath=..').textContent()) ?? '').replace(/\s+/g, ' ');
  });
  account.id = await signedInId(page);
  const stored = await storageDump(page);
  const afterFirst = await listedAccounts(harness.ctl);
  await context.clearCookies();
  const refused = await signInAt(page, `/invite#${account.invite}`, freshSubject(engine));
  const afterSecond = await listedAccounts(harness.ctl);

  // Assert
  expect(inviteText).toContain(
    'Your account is created on the first sign-in; the invite works once.',
  );
  expect(landed).toBe(`${origin}/`);
  expect(account.id).not.toBeNull();
  expect(afterFirst.filter((id) => !before.has(id))).toEqual([account.id]);
  expect(refused).toBe(`${origin}/login?error=invitation_required`);
  await expect(page.getByText('This account is not invited.')).toBeVisible();
  await expect(
    page.getByText(/This account is not invited\. No account was created\./),
  ).toBeVisible();
  expect(afterSecond.filter((id) => !afterFirst.includes(id))).toEqual([]);
  expect(await signedInId(page)).toBeNull();
  expect(logs.net.map(sentUrl).filter((u) => u.includes(account.invite))).toEqual([]);
  expect(attemptBodies(logs).map((b) => b['invite_token'])).toEqual([
    account.invite,
    account.invite,
  ]);
  expect(stored).not.toContain(account.invite);
});

test('AC-4 (FT-N-20) not invited: an unknown identity without an invite gets the text, no session and no account', async ({
  page,
  harness,
  engine,
}) => {
  // Arrange
  const before = await listedAccounts(harness.ctl);

  // Act
  const refused = await signInAt(page, '/login', freshSubject(engine));
  const after = await listedAccounts(harness.ctl);

  // Assert
  expect(refused).toBe(`${origin}/login?error=invitation_required`);
  await expect(page.getByText('This account is not invited.')).toBeVisible();
  expect(await signedInId(page)).toBeNull();
  expect(after.filter((id) => !before.includes(id))).toEqual([]);
});

test('AC-4 (FT-N-20) deactivated: a disabled account gets the deactivated text and no session', async ({
  page,
  account,
  context,
  harness,
}) => {
  // Arrange
  const id = await account.signIn(page);
  const admin = await adminApi(harness.state.adminId);
  try {
    await setAccountState(admin, id, 'disabled');
    await context.clearCookies();

    // Act
    const refused = await signInAt(page, '/login', account.subject);

    // Assert
    expect(refused).toBe(`${origin}/login?error=account_not_active`);
    await expect(page.getByText('This account is deactivated.')).toBeVisible();
    await expect(page.getByText('Ask your administrator to turn it back on.')).toBeVisible();
    expect(await signedInId(page)).toBeNull();
  } finally {
    // Back to active, so the fixture's purge deletes an account in its usual state.
    await setAccountState(admin, id, 'active');
    await admin.dispose();
  }
});

test('AC-6 (ST-16-4 redirect half): hostile return values land on /, a relative one on its path, only the provider is left for', async ({
  page,
  account,
  context,
  logs,
}) => {
  test.setTimeout(240_000);
  // Arrange
  const dialogs: string[] = [];
  page.on('dialog', (dialog) => {
    dialogs.push(dialog.message());
    dialog.dismiss().catch((error: unknown) => dialogs.push(`dismiss failed: ${String(error)}`));
  });
  await account.signIn(page);
  const attemptsBefore = attemptBodies(logs).length;
  const landed: [string, string][] = [];

  // Act
  for (const value of [...HOSTILE_RETURNS, '/files/x']) {
    await context.clearCookies();
    const location = await signInAt(
      page,
      `/login?return=${encodeURIComponent(value)}`,
      account.subject,
    );
    landed.push([value, location]);
  }
  await page.goto('/login');

  // Assert
  expect(landed).toEqual([
    ...HOSTILE_RETURNS.map((v): [string, string] => [v, `${origin}/`]),
    ['/files/x', `${origin}/files/x`],
  ]);
  expect(
    attemptBodies(logs)
      .slice(attemptsBefore)
      .map((b) => b['return_to']),
  ).toEqual(['/', '/', '/', '/', '/files/x']);
  const provider = new URL(settings.idpUrl);
  const leftFor = logs.net
    .filter((e) => e.request.isNavigationRequest() && e.request.frame() === page.mainFrame())
    .filter((e) => e.url.origin !== origin)
    .map((e) => [e.url.origin, e.url.pathname, e.url.searchParams.get('redirect_uri')]);
  expect(new Set(leftFor.map((n) => JSON.stringify(n)))).toEqual(
    new Set([
      JSON.stringify([
        provider.origin,
        '/authorize',
        `${origin}/api/v1/auth/providers/oidc/callback`,
      ]),
    ]),
  );
  expect(logs.foreignHosts(origin)).toEqual([provider.host]);
  expect(dialogs).toEqual([]);
  // A signed-in user opening the sign-in page goes to the files page.
  await expect(page).toHaveURL(`${origin}/`);
  await expect(filesRegion(page)).toBeVisible();
});

test('NFR storage blocked: sign-in by invite works with storage and IndexedDB throwing', async ({
  page,
  account,
  logs,
}) => {
  // Arrange
  await page.addInitScript(() => {
    const refuse = () => {
      throw new DOMException('storage blocked by the test', 'SecurityError');
    };
    Storage.prototype.getItem = refuse;
    Storage.prototype.setItem = refuse;
    Object.defineProperty(globalThis, 'indexedDB', { get: refuse, configurable: true });
  });

  // Act
  const landed = await signInAt(page, `/invite#${account.invite}`, account.subject);
  account.id = await signedInId(page);

  // Assert
  expect(landed).toBe(`${origin}/`);
  expect(account.id).not.toBeNull();
  await expect(filesRegion(page)).toBeVisible();
  expect(logs.pageErrors).toEqual([]);
});
