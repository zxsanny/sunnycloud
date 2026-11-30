// AZ-3938 (file browser) browser legs on the web harness: IT-16-16 listing and move halves (AC-1, AC-3, AC-5),
// ST-16-1 browse half (AC-4), the view preference with storage blocked (AC-6, ST-16-2) and the empty and loading
// states (AC-7), against the real api image behind the release Caddyfile.
import type { Page } from '@playwright/test';
import {
  entry,
  filesRegion,
  folderLoaded,
  openFilesPage,
  rootId,
  seedFolder,
  uploadInUi,
} from './harness/app';
import { expect, origin, test } from './harness/fixtures';

const writeHeaders = { Origin: origin };

/** A folder under `parentId` made through the API with the page's cookies; its node id. */
async function apiFolder(page: Page, parentId: string, name: string): Promise<string> {
  const made = await page.request.post('/api/v1/nodes', {
    data: { parent_id: parentId, name },
    headers: writeHeaders,
  });
  expect(made.status(), `${name}: ${await made.text()}`).toBe(201);
  return ((await made.json()) as { node_id: string }).node_id;
}

/** DS-02's size as folders (files need the upload path): `count` entries under `parentId`, ids by name. */
async function seedEntries(
  page: Page,
  parentId: string,
  names: string[],
): Promise<Map<string, string>> {
  const ids = new Map<string, string>();
  const lanes = 32;
  for (let at = 0; at < names.length; at += lanes) {
    const batch = names.slice(at, at + lanes);
    const made = await Promise.all(batch.map((name) => apiFolder(page, parentId, name)));
    batch.forEach((name, i) => ids.set(name, made[i] ?? ''));
  }
  return ids;
}

/** One sample of the rendered list after an optional scroll of most of a viewport. */
function sampleList(page: Page, scroll: boolean) {
  return page.evaluate(async (scrollDown) => {
    if (scrollDown) window.scrollBy(0, Math.floor(window.innerHeight * 0.8));
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const rows = [...document.querySelectorAll('[data-entry]')].map(
      (row) =>
        [
          Number(row.getAttribute('data-index')),
          row.querySelector('input[type="checkbox"]')?.getAttribute('aria-label') ?? '',
        ] as [number, string],
    );
    const bottom = window.scrollY + window.innerHeight;
    return {
      rows,
      bodyRows: document.querySelectorAll('[data-virtual-list] tbody tr').length,
      placeholders: document.querySelectorAll('[data-placeholder]').length,
      atEnd: bottom >= document.documentElement.scrollHeight - 2,
    };
  }, scroll);
}

test('IT-16-16 listing half (AC-1, AC-5): 10,000 entries once each, <= 200 rows, the server cursors, no cross-page select', async ({
  page,
  account,
}) => {
  test.setTimeout(600_000);
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);
  const big = await seedFolder(page, `ds-02-${Date.now()}`);
  const names = Array.from({ length: 10_000 }, (_, i) => `e-${String(i).padStart(5, '0')}`);
  const ids = await seedEntries(page, big, names);
  const afters: (string | null)[] = [];
  const nexts = new Map<string | null, string | null>();
  const deletes: string[] = [];
  page.on('request', (request) => {
    const url = new URL(request.url());
    if (url.pathname === `/api/v1/nodes/${big}/children`)
      afters.push(url.searchParams.get('after'));
    if (request.method() === 'DELETE') deletes.push(url.pathname);
  });
  page.on('response', async (response) => {
    const url = new URL(response.url());
    if (url.pathname !== `/api/v1/nodes/${big}/children` || !response.ok()) return;
    nexts.set(
      url.searchParams.get('after'),
      ((await response.json()) as { next: string | null }).next,
    );
  });
  await openFilesPage(page, `/folders/${big}`);
  await expect(entry(page, 'e-00000')).toBeVisible();
  // The realtime channel's first Hello reads the first page once more (folderStore.reload); sample after it landed,
  // so the chain below is one walk from that page.
  await expect.poll(() => afters.filter((after) => after === null).length).toBe(2);
  await expect.poll(() => nexts.has(null)).toBe(true);

  // Act: down the list most of a viewport at a time; where the next page is due, wait for it and look again
  const seen = new Map<number, string>();
  let most = 0;
  let mostEntries = 0;
  let scroll = false;
  for (let step = 0; step < 20_000; step += 1) {
    const sample = await sampleList(page, scroll);
    most = Math.max(most, sample.bodyRows);
    mostEntries = Math.max(mostEntries, sample.rows.length);
    for (const [index, label] of sample.rows) seen.set(index, label.replace(/^Select /, ''));
    if (sample.placeholders > 0) {
      await page.waitForFunction(
        () => document.querySelectorAll('[data-placeholder]').length === 0,
      );
      scroll = false;
      continue;
    }
    if (sample.atEnd) break;
    scroll = true;
  }

  // Assert (AC-1)
  expect(mostEntries, 'entry rows in the DOM at any sample').toBeLessThanOrEqual(200);
  // Entries and placeholders together stay within 200; the two spacer rows hold the height of the rest.
  expect(most, 'table body rows at any sample').toBeLessThanOrEqual(200 + 2);
  expect(seen.size).toBe(10_000);
  expect(new Set(seen.values()).size).toBe(10_000);
  expect([...seen.values()].sort()).toEqual(names);
  const walk = afters.slice(1); // the open's first page, then the Hello reload's walk
  expect(afters[0]).toBeNull();
  expect(walk[0]).toBeNull();
  expect(walk.length).toBe(Math.ceil(10_000 / 200));
  for (let i = 1; i < walk.length; i += 1) expect(walk[i]).toBe(nexts.get(walk[i - 1] ?? null));

  // Act (AC-5): back at the top, tick two loaded rows and delete the selection
  await page.evaluate(() => window.scrollTo(0, 0));
  const region = filesRegion(page);
  await region.getByRole('checkbox', { name: 'Select e-00001', exact: true }).check();
  await region.getByRole('checkbox', { name: 'Select e-00003', exact: true }).check();
  const bar = region.getByRole('toolbar', { name: 'Selected items' });
  await expect(bar).toContainText('2 items selected');
  await bar.getByRole('button', { name: 'Delete' }).click();
  await region
    .getByRole('group', { name: 'Confirm delete of the selection' })
    .getByRole('button', { name: 'Delete' })
    .click();
  await expect(entry(page, 'e-00003')).toBeHidden();

  // Assert (AC-5)
  expect(await region.locator('thead input').count()).toBe(0);
  await expect(region.getByText(/select all/i)).toHaveCount(0);
  expect(await region.getByRole('checkbox').count()).toBeLessThanOrEqual(200);
  expect(deletes.sort()).toEqual(
    [`/api/v1/nodes/${ids.get('e-00001')}`, `/api/v1/nodes/${ids.get('e-00003')}`].sort(),
  );
});

test('IT-16-16 move half (AC-3): after another client moves the open folder and renames a file, a refresh shows the server state', async ({
  page,
  account,
}) => {
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);
  const stamp = Date.now();
  const oldParent = await seedFolder(page, `old-parent-${stamp}`);
  const newParent = await seedFolder(page, `new-parent-${stamp}`);
  const open = await apiFolder(page, oldParent, 'moving-folder');
  await openFilesPage(page, `/folders/${open}`);
  await uploadInUi(page, 'before-name.txt', Buffer.from('renamed elsewhere\n'));
  await expect(entry(page, 'before-name.txt')).toBeVisible();
  const breadcrumb = filesRegion(page).getByRole('navigation', { name: 'Breadcrumb' });
  await expect(breadcrumb).toContainText(`old-parent-${stamp}`);
  const listed = await page.request.get(`/api/v1/nodes/${open}/children`);
  const child = ((await listed.json()) as { items: { node_id: string }[] }).items[0]?.node_id;

  // Act: the second client (the API, not the page) moves the folder and renames the entry
  const moved = await page.request.patch(`/api/v1/nodes/${open}`, {
    data: { parent_id: newParent },
    headers: writeHeaders,
  });
  expect(moved.status(), await moved.text()).toBe(200);
  const renamed = await page.request.patch(`/api/v1/nodes/${child}`, {
    data: { name: 'after-name.txt' },
    headers: writeHeaders,
  });
  expect(renamed.status(), await renamed.text()).toBe(200);
  await page.reload();
  await folderLoaded(page);

  // Assert
  expect(new URL(page.url()).pathname).toBe(`/folders/${open}`);
  await expect(breadcrumb).toContainText(`new-parent-${stamp}`);
  await expect(breadcrumb).not.toContainText(`old-parent-${stamp}`);
  await expect(entry(page, 'after-name.txt')).toBeVisible();
  await expect(filesRegion(page).getByText('before-name.txt')).toHaveCount(0);
});

test('ST-16-1 browse half (AC-4) @webkit: hostile names render as text, long names truncate with the full name as tooltip, 0 scripts run', async ({
  page,
  account,
  logs,
}) => {
  // Arrange
  await page.addInitScript(() => {
    const flag = window as unknown as { __ran: number };
    flag.__ran = 0;
    window.alert = () => {
      flag.__ran += 1;
    };
  });
  let dialogs = 0;
  page.on('dialog', (dialog) => {
    dialogs += 1;
    void dialog.dismiss();
  });
  await account.signIn(page);
  await openFilesPage(page);
  const folder = await seedFolder(page, `hostile-${Date.now()}`);
  const long = 'n'.repeat(251) + '.txt';
  // `"><script>alert(1)</script>` holds a `/`, which no name may hold (shared names rule): the case lists a script
  // payload without one and checks that the server refuses the one with it.
  const hostile = ['<img src=x onerror=alert(1)>', '"><svg onload=alert(1)>', long];
  for (const name of hostile) await apiFolder(page, folder, name);
  // The server refuses bidi control characters and `/` in names (shared names rule), so no such entry can be listed.
  const bidi = await page.request.post('/api/v1/nodes', {
    data: { parent_id: folder, name: 'invoice‮txt.exe' },
    headers: writeHeaders,
  });
  const slashed = await page.request.post('/api/v1/nodes', {
    data: { parent_id: folder, name: '"><script>alert(1)</script>' },
    headers: writeHeaders,
  });

  // Act
  await openFilesPage(page, `/folders/${folder}`);
  await expect(entry(page, long)).toBeVisible();

  // Assert
  expect(bidi.status()).toBe(422);
  expect(slashed.status()).toBe(422);
  for (const name of hostile) {
    const link = entry(page, name);
    await expect(link).toHaveText(name);
    await expect(link).toHaveAttribute('title', name);
  }
  const clipped = await entry(page, long).evaluate((el) => el.scrollWidth > el.clientWidth);
  expect(clipped, 'the 255-character name is cut with an ellipsis').toBe(true);
  expect(await filesRegion(page).locator('img[src="x"], script').count()).toBe(0);
  expect(await page.evaluate(() => (window as unknown as { __ran: number }).__ran)).toBe(0);
  expect(dialogs).toBe(0);
  expect(logs.pageErrors).toEqual([]);
});

test('AC-6: the photo grid is kept after a reload; with storage blocked the page works and shows the list', async ({
  page,
  account,
  logs,
}) => {
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);
  await apiFolder(page, await rootId(page), `grid-${Date.now()}`);
  const grid = filesRegion(page).getByRole('button', { name: 'Photo grid' });

  // Act (kept)
  await openFilesPage(page);
  await grid.click();
  await page.reload();
  await folderLoaded(page);

  // Assert (kept)
  await expect(grid).toHaveAttribute('aria-pressed', 'true');
  await expect(filesRegion(page).getByRole('list', { name: 'Photo grid' })).toBeVisible();

  // Act (blocked): a new page of the same context whose storage throws on every access
  const blocked = await page.context().newPage();
  await blocked.addInitScript(() => {
    Object.defineProperty(window, 'localStorage', {
      configurable: true,
      get() {
        throw new DOMException('blocked', 'SecurityError');
      },
    });
  });
  await openFilesPage(blocked);

  // Assert (blocked)
  await expect(filesRegion(blocked).getByRole('button', { name: 'List view' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(filesRegion(blocked).getByRole('table')).toBeVisible();
  await filesRegion(blocked).getByRole('button', { name: 'Photo grid' }).click();
  await expect(filesRegion(blocked).getByRole('list', { name: 'Photo grid' })).toBeVisible();
  expect(logs.pageErrors).toEqual([]);
  await blocked.close();
});

test('AC-7: an empty folder shows its upload action and the desktop app pointer; a slow listing shows skeleton rows', async ({
  page,
  account,
}) => {
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);
  const empty = await seedFolder(page, `empty-${Date.now()}`);
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.route(`**/api/v1/nodes/${empty}/children*`, async (route) => {
    await held;
    await route.continue();
  });

  // Act
  await page.goto(`/folders/${empty}`);
  const loading = filesRegion(page).getByLabel('Loading the folder');

  // Assert (loading): rows of the list's shape, a file row's 52 px each (give or take the 1 px border)
  await expect(loading).toBeVisible();
  // Measured through the protocol (boundingBox), not a script in the page: Firefox's page crashed on `evaluateAll`
  // here while the listing request was held (three runs, batch 149).
  const rows = loading.locator('tr');
  const heights: number[] = [];
  for (let i = 0; i < (await rows.count()); i += 1)
    heights.push((await rows.nth(i).boundingBox())?.height ?? 0);
  expect(heights.length).toBeGreaterThan(0);
  for (const height of heights) expect(Math.abs(height - 52)).toBeLessThanOrEqual(1.5);
  expect(await loading.locator('.animate-pulse-soft').count()).toBeGreaterThan(heights.length);

  // Act (answer)
  release();

  // Assert (empty)
  await expect(filesRegion(page).getByText('This folder is empty')).toBeVisible();
  await expect(filesRegion(page).getByText(/the desktop app syncs faster/)).toBeVisible();
  await expect(
    filesRegion(page).getByRole('button', { name: 'Upload files' }).last(),
  ).toBeEnabled();
});
