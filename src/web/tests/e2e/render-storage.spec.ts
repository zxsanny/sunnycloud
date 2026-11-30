// AZ-3947 AC-5 (ST-16-2, AC-58) on the web harness: no secret in browser storage after sign-in, an upload, the resume
// of a large upload in a new tab and a device code typed on the approval page; and the same run with every storage
// throwing. The invite half of ST-16-2 is sign-in.spec.ts AC-7, the setup-token half sign-in-first-run.spec.ts.
import { randomBytes } from 'node:crypto';
import { writeFileSync } from 'node:fs';
import { request, type Page, type Route } from '@playwright/test';
import { entry, filesRegion, notice, openFilesPage, seedFolder, uploadInUi } from './harness/app';
import { settings } from './harness/env';
import { expect, origin, test } from './harness/fixtures';

const JOB = { timeout: 60_000 };
const BLOCKS = /\/api\/v1\/uploads\/[^/]+\/blocks\/\d+$/;
/** Above the 2 MiB single-request limit, so the upload has a session and a resume record. */
const LARGE_BYTES = 6 * 1024 * 1024;

interface DeviceGrant {
  device_code: string;
  user_code: string;
}

/** A desktop client's device grant (RFC 8628), asked without the page's session. */
async function deviceGrant(): Promise<DeviceGrant> {
  const api = await request.newContext({ baseURL: settings.baseUrl });
  try {
    const answer = await api.post('/api/v1/device-grants', {
      data: { device_name: 'render-storage-check', platform: 'linux' },
    });
    expect(answer.status(), await answer.text()).toBe(200);
    return (await answer.json()) as DeviceGrant;
  } finally {
    await api.dispose();
  }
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

/** The sentinels a dump holds, by label (none expected). */
function found(dump: string, sentinels: Record<string, string>): string[] {
  return Object.entries(sentinels)
    .filter(([, value]) => dump.includes(value))
    .map(([label]) => label);
}

/** The device approval page given the code: the review of the grant follows. */
async function typeDeviceCode(page: Page, code: string): Promise<void> {
  await page.goto('/device');
  await page.getByLabel('Code').fill(code);
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(page.getByRole('heading', { name: 'Approve this sign-in?' })).toBeVisible();
}

async function openFreshFolder(page: Page): Promise<string> {
  await openFilesPage(page);
  const folder = await seedFolder(page, `storage-${Date.now()}`);
  await openFilesPage(page, `/folders/${folder}`);
  await expect(page.getByRole('status', { name: 'Live updates: Live' })).toBeVisible();
  return folder;
}

test('ST-16-2 (AC-5): after sign-in, upload, resume and a device code, no storage holds the session, the code or the invite', async ({
  page,
  account,
  context,
  logs,
}, testInfo) => {
  test.setTimeout(240_000);
  // Arrange: the large file on disk, so the resumed pick has the same name, size and modified time.
  const large = testInfo.outputPath('resume.bin');
  writeFileSync(large, randomBytes(LARGE_BYTES));
  const grant = await deviceGrant();
  await account.signIn(page);
  const session = (await context.cookies(origin)).filter(
    (cookie) => cookie.httpOnly && cookie.value.length >= 16,
  );
  const sentinels: Record<string, string> = {
    invite: account.invite,
    'device user code': grant.user_code,
    'device user code without the dash': grant.user_code.replace(/-/g, ''),
    'device code': grant.device_code,
    ...Object.fromEntries(session.map((cookie) => [`cookie ${cookie.name}`, cookie.value])),
  };
  const folder = await openFreshFolder(page);

  // Act: a small upload; a large one whose blocks are held, so the tab closes with the upload running.
  await uploadInUi(page, 'small.txt', Buffer.from('a small upload\n'));
  await expect(entry(page, 'small.txt')).toBeVisible(JOB);
  const held: Route[] = [];
  await page.route(BLOCKS, (route) => {
    held.push(route);
  });
  await filesRegion(page).getByLabel('Choose files to upload').setInputFiles(large);
  await expect
    .poll(() => held.length, { timeout: 30_000, message: 'a block of the large upload was sent' })
    .toBeGreaterThan(0);
  await expect(page.getByRole('progressbar', { name: 'resume.bin uploaded' })).toBeVisible();
  const second = await context.newPage();
  await page.close();
  await openFilesPage(second, `/folders/${folder}`);
  await expect(
    second.getByText('1 upload stopped when the tab closed.', { exact: true }),
  ).toBeVisible();
  const whileStopped = await storageDump(second);
  const chooser = second.waitForEvent('filechooser');
  await second.getByRole('button', { name: 'Select file', exact: true }).click();
  await (await chooser).setFiles(large);
  await expect(entry(second, 'resume.bin')).toBeVisible(JOB);
  await typeDeviceCode(second, grant.user_code);
  const atEnd = await storageDump(second);

  // Assert
  expect(session.length, 'the session cookie of the sign-in').toBeGreaterThan(0);
  expect(whileStopped, 'the dump reads the resume record').toContain('resume.bin');
  expect(found(whileStopped, sentinels), 'sentinels while the upload was stopped').toEqual([]);
  expect(found(atEnd, sentinels), 'sentinels at the end').toEqual([]);
  expect(logs.pageErrors).toEqual([]);
  await second.close();
});

test('ST-16-2 storage blocked (AC-5): sign-in, uploads and the device page work with every storage throwing', async ({
  page,
  account,
  logs,
}) => {
  test.setTimeout(180_000);
  // Arrange: on the app's origin only (the mock provider's page is left alone), every storage throws when touched.
  await page.addInitScript((appOrigin) => {
    if (location.origin !== appOrigin) return;
    const refuse = () => {
      throw new DOMException('storage blocked by the test', 'SecurityError');
    };
    for (const name of ['localStorage', 'sessionStorage', 'indexedDB', 'caches'])
      Object.defineProperty(window, name, { configurable: true, get: refuse });
  }, origin);
  const grant = await deviceGrant();

  // Act
  await account.signIn(page);
  await openFreshFolder(page);
  await uploadInUi(page, 'small.txt', Buffer.from('a small upload\n'));
  await uploadInUi(page, 'large.bin', randomBytes(LARGE_BYTES));
  await expect(entry(page, 'small.txt')).toBeVisible(JOB);
  await expect(entry(page, 'large.bin')).toBeVisible(JOB);

  // Assert: the uploads went through; a resume cannot be kept here, and the page says so instead of failing.
  await expect(
    notice(page, 'Interrupted uploads cannot be resumed in this browser.'),
  ).toBeVisible();
  await typeDeviceCode(page, grant.user_code);
  expect(logs.pageErrors).toEqual([]);
});
