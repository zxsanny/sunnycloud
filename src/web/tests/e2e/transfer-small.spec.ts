// AZ-3939 (TransferService, small-file path) on the web harness: IT-16-3 (AC-1 size boundary, AC-2 batches and a
// retried batch, AC-3 staging cap) and AC-7 (cancel), against the real stack. The page's Worker sends the staging and
// batch requests; the context's network log sees them.
import type { Page, Route } from '@playwright/test';
import { filesRegion, openFilesPage, rootId } from './harness/app';
import { expect, origin, test } from './harness/fixtures';
import type { NetEntry } from './harness/collectors';

const MIB = 1024 * 1024;
const STAGE = /^\/api\/v1\/staged-uploads\/[0-9a-f-]{36}$/;
const BATCH = '/api/v1/commits:batch';

interface BatchBody {
  commit_id: string;
  entries: { staged_key: string; name: string; parent_id: string }[];
}

const file = (name: string, size: number, fill = 7) => ({
  name,
  mimeType: 'application/octet-stream',
  buffer: Buffer.alloc(size, fill),
});
const numbered = (count: number, prefix: string) =>
  Array.from({ length: count }, (_, i) => ({
    name: `${prefix}-${String(i).padStart(3, '0')}.txt`,
    mimeType: 'text/plain',
    buffer: Buffer.from(`${prefix} file ${i}\n`),
  }));

function pick(page: Page, files: ReturnType<typeof file>[]) {
  return filesRegion(page).getByLabel('Choose files to upload').setInputFiles(files);
}

function transfers(page: Page) {
  return page.getByRole('complementary', { name: /^Transfers/ });
}

/** Every name in a folder, read from the server page by page. */
async function allChildren(page: Page, folderId: string): Promise<string[]> {
  const names: string[] = [];
  let after: string | null = null;
  do {
    const query: string = after === null ? '' : `?after=${encodeURIComponent(after)}`;
    const listed = await page.request.get(`/api/v1/nodes/${folderId}/children${query}`);
    expect(listed.status()).toBe(200);
    const body = (await listed.json()) as { items: { name: string }[]; next: string | null };
    names.push(...body.items.map((item) => item.name));
    after = body.next;
  } while (after !== null);
  return names;
}

const api = (net: NetEntry[], method: string, test: (path: string) => boolean) =>
  net.filter((e) => e.url.origin === origin && e.method === method && test(e.url.pathname));
const batchesOf = (net: NetEntry[]) =>
  api(net, 'POST', (p) => p === BATCH).map((e) => e.request.postDataJSON() as BatchBody);

/** The page reads these limits from server-info (the server's own stay as configured). */
async function advertise(page: Page, limits: Record<string, number>) {
  await page.route('**/api/v1/server-info', async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ response: answer, json: { ...(await answer.json()), ...limits } });
  });
}

test('IT-16-3 AC-1: 2 MiB − 1 and 2 MiB are staged under their keys in one batch, 2 MiB + 1 takes the block path', async ({
  page,
  account,
  logs,
}) => {
  // Arrange: Chromium gives Playwright a request's body only for a request it intercepts, so the batch and session
  // requests pass through a route unchanged (the other cases of this file have routes of their own).
  await account.signIn(page);
  for (const path of ['**/api/v1/commits:batch', '**/api/v1/uploads'])
    await page.route(path, (route) => route.continue());
  await openFilesPage(page);
  const root = await rootId(page);

  // Act
  await pick(page, [
    file('below.bin', 2 * MIB - 1, 1),
    file('at.bin', 2 * MIB, 2),
    file('above.bin', 2 * MIB + 1, 3),
  ]);
  await expect
    .poll(async () => (await allChildren(page, root)).sort(), { timeout: 60_000 })
    .toEqual(['above.bin', 'at.bin', 'below.bin']);

  // Assert
  const staged = api(logs.net, 'PUT', (p) => STAGE.test(p));
  const batches = batchesOf(logs.net);
  const sessions = api(logs.net, 'POST', (p) => p === '/api/v1/uploads');
  expect(batches).toHaveLength(1);
  expect(batches[0]!.entries.map((e) => e.name).sort()).toEqual(['at.bin', 'below.bin']);
  expect(batches[0]!.entries.map((e) => e.staged_key).sort()).toEqual(
    staged.map((e) => e.url.pathname.split('/').pop()).sort(),
  );
  expect(sessions.map((e) => (e.request.postDataJSON() as { name: string }).name)).toEqual([
    'above.bin',
  ]);
});

test('IT-16-3 AC-2: at most 100 entries per batch, a batch whose answer was lost is sent again with its commit ID and gets the stored answer, 300 files', async ({
  page,
  account,
  logs,
}) => {
  test.setTimeout(180_000);
  // Arrange: the answer of the first batch is read from the server and the browser's connection is then reset.
  await advertise(page, { batch_max_entries: 100 });
  await account.signIn(page);
  await openFilesPage(page);
  const root = await rootId(page);
  let lost: unknown = null;
  await page.route(`**${BATCH}`, async (route: Route) => {
    if (lost !== null) return route.continue();
    const answer = await route.fetch({ maxRedirects: 0 });
    lost = await answer.json();
    await route.abort('connectionreset');
  });

  // Act
  await pick(page, numbered(300, 'cut'));
  await expect
    .poll(async () => (await allChildren(page, root)).length, { timeout: 120_000 })
    .toBe(300);
  await expect(transfers(page).getByText('300 of 300 files uploaded')).toBeVisible();

  // Assert
  const batches = batchesOf(logs.net);
  expect(Math.max(...batches.map((b) => b.entries.length))).toBeLessThanOrEqual(100);
  const first = batches[0]!;
  const again = batches.filter((b) => b.commit_id === first.commit_id);
  expect(again).toHaveLength(2);
  expect(again[1]!.entries).toEqual(first.entries);
  const retried = api(logs.net, 'POST', (p) => p === BATCH).filter(
    (e) => (e.request.postDataJSON() as BatchBody).commit_id === first.commit_id,
  )[1]!;
  expect(await (await retried.request.response())!.json()).toEqual(lost);
  expect(new Set(await allChildren(page, root)).size).toBe(300);
});

test('IT-16-3 AC-3: after StagedCapReached the page commits what is staged, then stages the rest, and all 300 end committed', async ({
  page,
  account,
  logs,
}) => {
  test.setTimeout(180_000);
  // Arrange: the 101st staging request is answered as the server answers a full staging area.
  await account.signIn(page);
  await openFilesPage(page);
  const root = await rootId(page);
  let staged = 0;
  let refusedKey = '';
  await page.route('**/api/v1/staged-uploads/*', async (route: Route) => {
    staged += 1;
    if (staged !== 101) return route.continue();
    refusedKey = new URL(route.request().url()).pathname.split('/').pop() ?? '';
    await route.fulfill({
      status: 409,
      contentType: 'application/problem+json',
      body: JSON.stringify({ status: 409, code: 'staged_cap_reached', title: 'Staged cap' }),
    });
  });

  // Act
  await pick(page, numbered(300, 'cap'));
  await expect
    .poll(async () => (await allChildren(page, root)).length, { timeout: 120_000 })
    .toBe(300);

  // Assert: the refused key went out again only after a batch was sent.
  const order = logs.net
    .filter((e) => e.url.origin === origin)
    .map((e) =>
      e.url.pathname === BATCH ? 'batch' : e.url.pathname.endsWith(refusedKey) ? 'refused' : '',
    )
    .filter(Boolean);
  expect(refusedKey).not.toBe('');
  expect(order.indexOf('refused')).toBeLessThan(order.indexOf('batch'));
  expect(order.lastIndexOf('refused')).toBeGreaterThan(order.indexOf('batch'));
  const committed = batchesOf(logs.net).flatMap((b) => b.entries.map((e) => e.name));
  expect(new Set(committed).size).toBe(300);
});

test('AC-7: a cancelled running selection sends nothing further and keeps what was committed; a cancelled queued file sends nothing', async ({
  page,
  account,
  logs,
}) => {
  test.setTimeout(180_000);
  // Arrange: 300 files fill the 200 in-flight files, so a file picked next waits in the queue. The next batch then
  // waits at the browser until the cancel was clicked (armed only after the pick: Firefox must not run page scripts,
  // which a pick of in-memory files does, while a route holds a request).
  await advertise(page, { batch_max_entries: 100 });
  await account.signIn(page);
  await openFilesPage(page);
  const root = await rootId(page);
  let armed = false;
  let held = false;
  let release: () => void = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  await page.route(`**${BATCH}`, async (route: Route) => {
    if (!armed || held) return route.continue();
    held = true;
    await released;
    await route.continue();
  });
  await pick(page, numbered(300, 'stop'));
  await pick(page, [file('queued.bin', 10)]);
  armed = true;
  const panel = transfers(page);
  await expect.poll(() => held, { timeout: 60_000 }).toBe(true);
  await expect(panel.getByRole('button', { name: 'Cancel queued.bin' })).toBeVisible();

  // Act
  await panel.getByRole('button', { name: 'Cancel queued.bin' }).click();
  await panel.getByRole('button', { name: 'Cancel 300 files' }).click();
  const stagedAtCancel = api(logs.net, 'PUT', (p) => STAGE.test(p)).length;
  const batchesAtCancel = batchesOf(logs.net);
  release();

  // Assert: the held batch ends with its answer; nothing is staged or committed after the cancel.
  const line = panel.getByText(/^Cancelled · \d+ of 300 files uploaded$/);
  await expect(line).toBeVisible({ timeout: 30_000 });
  const committed = batchesAtCancel.reduce((sum, b) => sum + b.entries.length, 0);
  await expect(line).toHaveText(`Cancelled · ${committed} of 300 files uploaded`);
  const names = await allChildren(page, root);
  expect(names).toHaveLength(committed);
  expect(names).not.toContain('queued.bin');
  expect(api(logs.net, 'PUT', (p) => STAGE.test(p))).toHaveLength(stagedAtCancel);
  expect(batchesOf(logs.net)).toHaveLength(batchesAtCancel.length);
  expect(api(logs.net, 'POST', (p) => p === '/api/v1/uploads')).toEqual([]);
});
