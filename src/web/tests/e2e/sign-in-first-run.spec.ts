// AZ-3936 AC-5 (IT-16-12, FT-P-64) and the setup-token half of AC-7 (ST-16-2): the first-run page on an empty
// database. The case restores the golden snapshot (no accounts), so the harness's first admin is gone: the admin the
// page makes (as the same subject the global setup uses) becomes the harness admin, in the state file and in the
// worker's state, so the later cases keep creating their invites. A failed run makes that admin the global setup's way.
import { randomBytes } from 'node:crypto';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import {
  bootstrapAdmin,
  listAccounts,
  restoreGolden,
  withHint,
  type Ctl,
} from './harness/accounts';
import { filesRegion } from './harness/app';
import type { Collectors } from './harness/collectors';
import { settings, STATE_FILE, webDir, type HarnessState } from './harness/env';
import { expect, origin, test } from './harness/fixtures';

const CALLBACK = /^\/api\/v1\/auth\/providers\/[^/]+\/callback$/;
/** The subject of the harness admin (globalSetup's `bootstrapAdmin`). */
const ADMIN_SUBJECT = 'alice';
const TOKEN_ERROR =
  'This setup token is not valid. A token works once and changes when the server restarts.';
// IT-16-12 names `/files`; the app's files page is `/` (src/web/src/app/routes.ts), `/account` another signed-in route.
const SIGNED_OUT_ROUTES = ['/login', '/invite#sc_inv_not-a-real-invite', '/', '/account'];

/** Runs `act` with the mock provider answering as `subject` (its `login_hint`). */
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

function tokenField(page: Page) {
  return page.getByLabel('Setup token');
}

/** Step 1 with `token`, "Continue", the provider of step 2 as `subject`; returns the callback's `Location`, absolute. */
async function firstRunWith(page: Page, token: string, subject: string): Promise<string> {
  return asSubject(page, subject, async () => {
    await tokenField(page).fill(token);
    await page.getByRole('button', { name: 'Continue', exact: true }).click();
    const callback = page.waitForResponse((r) => {
      const url = new URL(r.url());
      return url.origin === origin && CALLBACK.test(url.pathname);
    });
    await page
      .getByRole('region', { name: 'Sign-in options' })
      .getByRole('button', { name: /^Continue with / })
      .first()
      .click();
    return new URL((await callback).headers()['location'] ?? '', origin).href;
  });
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

/** Every place of the context a token could leak to: request URLs and sent headers, cookies, console lines. */
async function sentEverywhere(page: Page, logs: Collectors, lines: string[]): Promise<string> {
  const requests = await Promise.all(
    logs.net.map(async (e) => `${e.request.url()} ${JSON.stringify(await logs.sentHeaders(e))}`),
  );
  const cookies = (await page.context().cookies()).map((c) => `${c.name}=${c.value}`);
  return [...requests, ...cookies, ...lines].join('\n');
}

/** Makes `id` the harness admin for the rest of the run: the worker's state and the state file. */
function adoptAdmin(state: HarnessState, id: string): void {
  state.adminId = id;
  writeFileSync(join(webDir(), STATE_FILE), JSON.stringify(state));
}

/** After the case: exactly one account (the page's first admin) is adopted; otherwise the install starts over. */
async function settleAdmin(ctl: Ctl, state: HarnessState): Promise<void> {
  const accounts = await listAccounts(ctl);
  if (accounts.length === 1 && accounts[0]!.state === 'active') {
    adoptAdmin(state, accounts[0]!.id);
    return;
  }
  await restoreGolden(ctl);
  adoptAdmin(state, await bootstrapAdmin(ctl, ADMIN_SUBJECT));
}

test('AC-5 and AC-7 (IT-16-12, FT-P-64, ST-16-2): first run, a wrong and a replaced token refused, the first admin once', async ({
  page,
  harness,
  logs,
}) => {
  test.setTimeout(300_000);
  const consoleLines: string[] = [];
  page.on('console', (message) => consoleLines.push(message.text()));
  try {
    // Arrange
    await restoreGolden(harness.ctl);
    const replaced = await harness.ctl.operatorToken('admin', 'setup-token');
    const token = await harness.ctl.operatorToken('admin', 'setup-token');
    const redirected: string[] = [];
    for (const path of SIGNED_OUT_ROUTES) {
      await page.goto(path);
      await expect(page.getByRole('heading', { name: 'Set up this server' })).toBeVisible();
      redirected.push(new URL(page.url()).pathname);
    }
    const signInHeading = page.getByRole('heading', { name: 'Sign in to sunnycloud' });

    // Act
    // Well formed (the setup prefix and 32 random bytes) but never issued: a text without the `sc_set_` prefix is
    // refused at the login attempt (400) and never reaches the token check this case is about.
    const wrongToken = `sc_set_${randomBytes(32).toString('base64url')}`;
    const wrong = await firstRunWith(page, wrongToken, ADMIN_SUBJECT);
    await expect(tokenField(page)).toHaveAttribute('aria-invalid', 'true');
    const wrongText = await page.getByText(TOKEN_ERROR).textContent();
    const afterWrong = await listAccounts(harness.ctl);
    const sessionAfterWrong = (await page.request.get('/api/v1/accounts/me')).status();
    const old = await firstRunWith(page, replaced, ADMIN_SUBJECT);
    await expect(tokenField(page)).toHaveAttribute('aria-invalid', 'true');
    const oldText = await page.getByText(TOKEN_ERROR).textContent();
    const notInvitedShown = await page.getByText('This account is not invited.').count();
    const afterReplaced = await listAccounts(harness.ctl);
    await tokenField(page).fill(token);
    await page.getByRole('button', { name: 'Continue', exact: true }).click();
    await page.reload();
    const fieldAfterReload = await tokenField(page).inputValue();
    const landed = await firstRunWith(page, token, ADMIN_SUBJECT);
    await expect(filesRegion(page)).toBeVisible();
    const me = await page.request.get('/api/v1/accounts/me');
    const stored = await storageDump(page);
    const leaked = await sentEverywhere(page, logs, consoleLines);
    await page.goto('/setup');
    await expect(page).toHaveURL(`${origin}/`);
    const signedInSeesSetup = await page.getByText('Set up this server').count();
    await page.context().clearCookies();
    await page.goto('/setup');
    await expect(signInHeading).toBeVisible();
    const signedOutPath = new URL(page.url()).pathname;
    const signedOutSeesSetup = await page.getByText('Set up this server').count();

    // Assert
    expect(redirected).toEqual(SIGNED_OUT_ROUTES.map(() => '/setup'));
    expect(wrong).toBe(`${origin}/login?error=invitation_required`);
    expect(old).toBe(`${origin}/login?error=invitation_required`);
    expect([wrongText, oldText]).toEqual([TOKEN_ERROR, TOKEN_ERROR]);
    expect(notInvitedShown).toBe(0);
    expect(afterWrong).toEqual([]);
    expect(afterReplaced).toEqual([]);
    expect(sessionAfterWrong).toBe(401);
    expect(fieldAfterReload, 'a reload on step 2 shows step 1 with an empty field').toBe('');
    expect(landed).toBe(`${origin}/`);
    expect(me.status()).toBe(200);
    expect(((await me.json()) as { role: string }).role).toBe('admin');
    expect(await listAccounts(harness.ctl)).toHaveLength(1);
    const setupBodies = logs
      .apiRequests(origin)
      .filter((e) => e.method === 'POST' && e.url.pathname === '/api/v1/auth/login-attempts')
      .map((e) => e.request.postDataJSON() as Record<string, unknown>);
    expect(setupBodies.map((b) => [b['setup_token'], b['client_kind'], b['return_to']])).toEqual([
      // The first attempt carries the path the user came from (the last signed-out route, `/account`); the later
      // ones start from the error redirect's setup page, with no return path.
      [wrongToken, 'web', SIGNED_OUT_ROUTES.at(-1)],
      [replaced, 'web', '/'],
      [token, 'web', '/'],
    ]);
    expect(leaked).not.toContain(token);
    expect(leaked).not.toContain(replaced);
    expect(stored).not.toContain(token);
    expect(stored).not.toContain(replaced);
    expect(signedInSeesSetup).toBe(0);
    expect([signedOutPath, signedOutSeesSetup]).toEqual(['/login', 0]);
  } finally {
    await settleAdmin(harness.ctl, harness.state);
  }
});
