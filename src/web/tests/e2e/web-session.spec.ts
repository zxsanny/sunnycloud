// AZ-3935's browser legs on the web harness (AZ-3950, "Carried from AZ-3935"): IT-16-9 browser half (AC-9), IT-16-13
// page half (AC-1) and AC-10's reload half, against the api image's bundle behind the release Caddyfile.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  createFolderInUi,
  entry,
  filesRegion,
  folderLoaded,
  openFilesPage,
  openRowMenu,
  seedFolder,
  uploadInUi,
} from './harness/app';
import type { Collectors, NetEntry } from './harness/collectors';
import { settings } from './harness/env';
import { expect, origin, test } from './harness/fixtures';
import { fullSession } from './harness/session';

const WEB_VERSION = (
  JSON.parse(readFileSync(join(import.meta.dirname, '..', '..', 'package.json'), 'utf8')) as {
    version: string;
  }
).version;
const SAFE_METHODS = new Set(['GET', 'HEAD', 'OPTIONS']);

test('IT-16-9 browser half: 0 CSP violations and 0 foreign hosts over sign-in, browse, upload, download, share', async ({
  page,
  account,
  downloads,
  logs,
}) => {
  // Act
  const run = await fullSession(page, account, downloads);

  // Assert
  const provider = new URL(settings.idpUrl);
  expect(logs.csp, 'CSP violation events').toEqual([]);
  expect(logs.cspConsole, 'console lines naming the policy').toEqual([]);
  expect(logs.foreignHosts(origin), 'hosts other than the origin').toEqual([provider.host]);
  // The one request to the provider is the navigation to the address the API returned (login-attempts).
  const toProvider = logs.net.filter((e) => e.url.host === provider.host);
  expect(
    toProvider.map((e) => [e.method, e.url.pathname, e.request.isNavigationRequest()]),
  ).toEqual([['GET', '/authorize', true]]);
  expect(toProvider[0]!.url.searchParams.get('redirect_uri')).toBe(
    `${origin}/api/v1/auth/providers/oidc/callback`,
  );
  expect(run.shareUrl).toMatch(/\/s\//);
  expect(logs.pageErrors).toEqual([]);
});

// The policy has one source, deploy/compose/csp.txt, which the release Caddyfile carries; no API code sends it. The `browsers`
// service mounts the file at the same path relative to /web as it has relative to src/web in the repository.
const CSP_FILE = join(import.meta.dirname, '..', '..', '..', '..', 'deploy', 'compose', 'csp.txt');

test('IT-16-9 header half: the document carries the policy of csp.txt, exactly once', async ({
  page,
}) => {
  // Arrange
  expect(existsSync(CSP_FILE), `${CSP_FILE} is missing: mount deploy/compose/csp.txt`).toBe(true);
  const policy = readFileSync(CSP_FILE, 'utf8').trim();

  // Act
  const response = await page.goto('/');

  // Assert
  const sent = (await response!.headersArray())
    .filter((h) => h.name.toLowerCase() === 'content-security-policy')
    .map((h) => h.value);
  expect(sent).toEqual([policy]);
});

test('IT-16-13 page half @webkit: state-changing calls carry the origin headers and the client headers, no token', async ({
  page,
  account,
  logs,
  context,
}) => {
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);

  // Act
  await createFolderInUi(page, 'headers-folder');
  await entry(page, 'headers-folder').dblclick();
  await folderLoaded(page);
  await uploadInUi(page, 'headers.txt', Buffer.from('header check\n'));
  await expect(entry(page, 'headers.txt')).toBeVisible();
  await (await openRowMenu(page, 'headers.txt')).getByRole('menuitem', { name: 'Delete' }).click();
  await filesRegion(page)
    .getByRole('group', { name: 'Confirm delete' })
    .getByRole('button', { name: 'Delete' })
    .click();
  await expect(entry(page, 'headers.txt')).toBeHidden();
  const documentCookie = await page.evaluate(() => document.cookie);

  // Assert
  const api = logs.apiRequests(origin);
  const writes = api.filter((e) => !SAFE_METHODS.has(e.method));
  expect(api.filter((e) => e.method === 'POST').length, 'requests were logged').toBeGreaterThan(0);
  const kinds = new Set(
    writes.map((e) => `${e.method} ${e.url.pathname.replace(/[0-9a-f-]{36}/g, '{id}')}`),
  );
  expect([...kinds].sort()).toEqual(
    expect.arrayContaining([
      'DELETE /api/v1/nodes/{id}',
      'POST /api/v1/auth/login-attempts',
      'POST /api/v1/commits:batch',
      'POST /api/v1/nodes',
    ]),
  );
  const problems = (await Promise.all(writes.map((e) => writeProblems(logs, e)))).flat();
  expect(problems).toEqual([]);
  // The client headers are the ApiClient's: its fetch calls, not the browser's navigations (the provider callback).
  const calls = api.filter((e) => ['fetch', 'xhr'].includes(e.request.resourceType()));
  const clientHeaders = (await Promise.all(calls.map((e) => clientHeaderProblems(logs, e)))).flat();
  expect(clientHeaders).toEqual([]);
  const httpOnly = (await context.cookies()).filter((c) => c.httpOnly).map((c) => c.name);
  expect(httpOnly.length, 'the session is an HttpOnly cookie').toBeGreaterThan(0);
  for (const name of httpOnly) expect(documentCookie).not.toContain(`${name}=`);
});

/** What a state-changing request of the page lacks or has too much of (IT-16-13 "Expected"). */
async function writeProblems(logs: Collectors, entry: NetEntry): Promise<string[]> {
  const headers = await logs.sentHeaders(entry);
  const at = `${entry.method} ${entry.url.pathname}`;
  const problems: string[] = [];
  if (headers['origin'] !== origin) problems.push(`${at}: Origin ${headers['origin']}`);
  if (headers['sec-fetch-site'] !== 'same-origin')
    problems.push(`${at}: Sec-Fetch-Site ${headers['sec-fetch-site']}`);
  // Before the sign-in there is no cookie to send; after it, a missing Cookie means credentials were not sent.
  if (entry.afterSignIn && !headers['cookie'])
    problems.push(`${at}: no Cookie (credentials not same-origin)`);
  if ('authorization' in headers) problems.push(`${at}: Authorization header`);
  for (const name of Object.keys(headers))
    if (/csrf|xsrf/i.test(name)) problems.push(`${at}: ${name} header`);
  return problems;
}

/** Every API request of the page carries a request id and the client header (IT-16-14 "Expected", last clause). */
async function clientHeaderProblems(logs: Collectors, entry: NetEntry): Promise<string[]> {
  const headers = await logs.sentHeaders(entry);
  const at = `${entry.method} ${entry.url.pathname}`;
  const problems: string[] = [];
  if (!/^[0-9a-f-]{36}$/.test(headers['x-request-id'] ?? ''))
    problems.push(`${at}: X-Request-Id ${headers['x-request-id']}`);
  if (headers['x-sunnycloud-client'] !== `web/${WEB_VERSION}`)
    problems.push(`${at}: X-Sunnycloud-Client ${headers['x-sunnycloud-client']}`);
  return problems;
}

test('AC-10 reload half: a reload on a deep client route shows that route, an unknown one the not-found page', async ({
  page,
  account,
}) => {
  // Arrange
  await account.signIn(page);
  const name = 'deep-route-folder';
  const id = await seedFolder(page, name);
  await openFilesPage(page, `/folders/${id}`);

  // Act
  const reloaded = await page.reload();
  const crumb = filesRegion(page).getByRole('navigation', { name: 'Breadcrumb' });
  await expect(crumb).toContainText(name);
  const unknown = await page.goto('/no/such/client/route');
  await page.reload();

  // Assert
  expect([reloaded?.status(), reloaded?.headers()['content-type']]).toEqual([
    200,
    'text/html; charset=utf-8',
  ]);
  expect(unknown?.status()).toBe(200);
  await expect(page.getByRole('heading', { name: 'Page not found' })).toBeVisible();
});
