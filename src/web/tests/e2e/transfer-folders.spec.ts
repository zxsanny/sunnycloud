// AZ-3939 AC-6 on the web harness: a picked folder (real files on disk through the folder input) creates its
// subfolders through the API before their files and places each file in its folder; an empty folder inside a picked
// folder is not created (a folder pick gives files only); an empty folder dropped on the page is created.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import { filesRegion, openFilesPage, rootId } from './harness/app';
import { expect, origin, test } from './harness/fixtures';

interface Child {
  name: string;
  node_id: string;
  kind: 'file' | 'folder';
}

async function childrenOf(page: Page, folderId: string): Promise<Child[]> {
  const listed = await page.request.get(`/api/v1/nodes/${folderId}/children`);
  expect(listed.status()).toBe(200);
  return ((await listed.json()) as { items: Child[] }).items;
}

async function folderNamed(page: Page, parentId: string, name: string): Promise<string> {
  const found = (await childrenOf(page, parentId)).find(
    (c) => c.name === name && c.kind === 'folder',
  );
  expect(found, `folder ${name}`).toBeDefined();
  return found!.node_id;
}

const names = async (page: Page, folderId: string) =>
  (await childrenOf(page, folderId)).map((c) => c.name).sort();

test('AC-6: a picked folder creates its subfolders before their files, places every file, and skips its empty folder', async ({
  page,
  account,
  logs,
}) => {
  test.setTimeout(120_000);
  // Arrange: Trip/{a.txt, d.txt, day-1/{b.txt, night/c.txt}, empty/}
  const disk = mkdtempSync(join(tmpdir(), 'az3939-pick-'));
  const trip = join(disk, 'Trip');
  mkdirSync(join(trip, 'day-1', 'night'), { recursive: true });
  mkdirSync(join(trip, 'empty'));
  writeFileSync(join(trip, 'a.txt'), 'a\n');
  writeFileSync(join(trip, 'd.txt'), 'd\n');
  writeFileSync(join(trip, 'day-1', 'b.txt'), 'b\n');
  writeFileSync(join(trip, 'day-1', 'night', 'c.txt'), 'c\n');
  await account.signIn(page);
  // Chromium gives Playwright a request's body only for a request it intercepts: the folder requests pass through a
  // route unchanged, so their names can be read.
  await page.route('**/api/v1/nodes', (route) => route.continue());
  await openFilesPage(page);
  const root = await rootId(page);

  try {
    // Act
    await filesRegion(page).getByLabel('Choose a folder to upload').setInputFiles(trip);
    await expect(
      page.getByRole('complementary', { name: /^Transfers/ }).getByText('4 of 4 files uploaded'),
    ).toBeVisible({ timeout: 60_000 });

    // Assert
    const tripId = await folderNamed(page, root, 'Trip');
    const dayId = await folderNamed(page, tripId, 'day-1');
    const nightId = await folderNamed(page, dayId, 'night');
    expect(await names(page, tripId)).toEqual(['a.txt', 'd.txt', 'day-1']);
    expect(await names(page, dayId)).toEqual(['b.txt', 'night']);
    expect(await names(page, nightId)).toEqual(['c.txt']);
    // Each folder was made once, each before the batch that committed into it.
    const sent = logs.net.filter((e) => e.url.origin === origin && e.method === 'POST');
    const made = sent.filter((e) => e.url.pathname === '/api/v1/nodes');
    expect(made.map((e) => (e.request.postDataJSON() as { name: string }).name)).toEqual([
      'Trip',
      'day-1',
      'night',
    ]);
    const firstBatch = sent.findIndex((e) => e.url.pathname === '/api/v1/commits:batch');
    expect(sent.indexOf(made[0]!)).toBeLessThan(firstBatch);
  } finally {
    rmSync(disk, { recursive: true, force: true });
  }
});

test('AC-6: an empty folder dropped on the page is created (the drop entries are scripted)', async ({
  page,
  account,
}) => {
  // Arrange: Playwright cannot drop a folder of the disk; the drop event carries an entry shaped like the browser's
  // FileSystemDirectoryEntry of an empty folder. Everything after the event is the page's own code and the server.
  await account.signIn(page);
  await openFilesPage(page);
  const root = await rootId(page);

  // Act
  await filesRegion(page).evaluate((region) => {
    const entry = {
      isDirectory: true,
      fullPath: '/dropped-empty',
      createReader: () => ({ readEntries: (done: (entries: unknown[]) => void) => done([]) }),
    };
    const item = { kind: 'file', getAsFile: () => null, webkitGetAsEntry: () => entry };
    const drop = new Event('drop', { bubbles: true, cancelable: true });
    Object.defineProperty(drop, 'dataTransfer', { value: { items: [item] } });
    region.dispatchEvent(drop);
  });

  // Assert
  await expect.poll(() => names(page, root), { timeout: 30_000 }).toEqual(['dropped-empty']);
  const dropped = await folderNamed(page, root, 'dropped-empty');
  expect(await names(page, dropped)).toEqual([]);
});
