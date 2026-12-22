// AZ-3671 AC-1..AC-4 in one real Chromium with no server stack: the page, its Worker, the WASM core and IndexedDB are
// real; the API is the fake servers of the unit tests (tests/ui/fakeApi.ts). Sizes are scaled down from the task's
// 300 MiB so a run takes seconds; the heap bound and the 50 GiB runs are not covered here.
import { mkdtempSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { patternBytes } from '../support/files';
import { fileHashOf } from '../support/contentServer';
import { thumbStateBytes } from '../support/realtimeFrames';
import { FakeApi } from './fakeApi';

const MIB = 1024 * 1024;
const WHEN = new Date('2026-01-02T03:04:05Z');
const folders: string[] = [];

/** A file on disk with a fixed modified time: a picked file keeps it, so "the same file" is the same for the page. */
function onDisk(name: string, bytes: Uint8Array, when = WHEN): string {
  const dir = mkdtempSync(join(tmpdir(), 'sc-ui-'));
  folders.push(dir);
  const path = join(dir, name);
  writeFileSync(path, bytes);
  utimesSync(path, when, when);
  return path;
}

test.afterAll(() => {
  for (const dir of folders) rmSync(dir, { recursive: true, force: true });
});

async function start(page: Page, api: FakeApi) {
  await api.attach(page.context());
  // Chromium verifies a download only when it can save through its save dialog, which a test cannot answer: the dialog
  // is replaced by a file of the page's private storage, a real handle the Worker can write to.
  await page.addInitScript(() => {
    (window as unknown as Record<string, unknown>)['showSaveFilePicker'] = async (options: {
      suggestedName: string;
    }) =>
      (await navigator.storage.getDirectory()).getFileHandle(`saved-${options.suggestedName}`, {
        create: true,
      });
  });
  await page.goto('/');
}

const picker = (page: Page) => page.getByLabel('Choose files to upload');

/** The bytes the page saved under this name through the replaced save dialog; null when no file was made. */
const savedSize = (page: Page, name: string) =>
  page.evaluate(async (file) => {
    const root = await navigator.storage.getDirectory();
    try {
      return (await (await root.getFileHandle(`saved-${file}`)).getFile()).size;
    } catch {
      return null;
    }
  }, name);

test('drops 20 small files and one large file: one batch, up to four lanes, 21 listed', async ({
  page,
}) => {
  // Arrange
  const api = new FakeApi({ blockDelayMs: 200 });
  const small = Array.from({ length: 20 }, (_, i) =>
    onDisk(`note-${String(i).padStart(2, '0')}.txt`, Buffer.from(`note ${i}\n`)),
  );
  const large = onDisk('movie.bin', patternBytes(12 * MIB));
  await start(page, api);
  await expect(page.getByText('This folder is empty')).toBeVisible();

  // Act
  await picker(page).setInputFiles([...small, large]);

  // Assert
  await expect.poll(() => api.uploads.nodes.length).toBe(21);
  await expect(page.getByText(/^note-\d\d\.txt$/)).toHaveCount(20);
  await expect(page.getByRole('row', { name: 'movie.bin' })).toBeVisible();
  expect(api.uploads.batches.map((batch) => batch.entries)).toEqual([20]);
  expect(api.uploads.blockLog).toHaveLength(6);
  expect(api.uploads.maxConcurrentBlocks).toBeGreaterThan(1);
  expect(api.uploads.maxConcurrentBlocks).toBeLessThanOrEqual(4);
});

test('the page lets go of its files once their uploads have ended', async ({ page }) => {
  // Arrange
  const api = new FakeApi({ blockDelayMs: 200 });
  await start(page, api);
  await expect(page.getByText('This folder is empty')).toBeVisible();
  const cdp = await page.context().newCDPSession(page);
  const filesHeld = async () => {
    await cdp.send('HeapProfiler.collectGarbage');
    const prototype = await cdp.send('Runtime.evaluate', { expression: 'File.prototype' });
    const { objects } = await cdp.send('Runtime.queryObjects', {
      prototypeObjectId: prototype.result.objectId ?? '',
      objectGroup: 'files',
    });
    const names = await cdp.send('Runtime.callFunctionOn', {
      objectId: objects.objectId,
      functionDeclaration: 'function () { return Array.from(this, (file) => file.name); }',
      returnByValue: true,
    });
    await cdp.send('Runtime.releaseObjectGroup', { objectGroup: 'files' });
    return names.result.value as string[];
  };

  // Act
  // Dropped files the page makes itself: the test driver keeps the files it puts into a file input.
  await page.getByText('This folder is empty').evaluate((target, mib) => {
    const dataTransfer = new DataTransfer();
    for (const name of ['note-1.txt', 'note-2.txt']) dataTransfer.items.add(new File([name], name));
    for (const name of ['movie-1.bin', 'movie-2.bin']) {
      dataTransfer.items.add(new File([new Uint8Array(5 * mib)], name));
    }
    target.dispatchEvent(new DragEvent('drop', { dataTransfer, bubbles: true, cancelable: true }));
  }, MIB);
  await expect.poll(() => api.uploads.blockLog.length).toBeGreaterThan(0);
  const during = await filesHeld();
  await expect.poll(() => api.uploads.nodes.length).toBe(4);

  // Assert
  expect(during.length).toBeGreaterThan(0);
  await expect.poll(filesHeld).toEqual([]);
});

test('a reloaded tab resumes the same file and resends at most 10 MiB', async ({ page }) => {
  // Arrange
  const api = new FakeApi({ blockDelayMs: 300 });
  const big = onDisk('archive.bin', patternBytes(20 * MIB));
  // The rest of the file waits, or on a busy computer the upload ends before the reload and nothing is left to resume.
  api.uploads.faults.push((_request, route) =>
    route.includes('/blocks/') && api.uploads.blockLog.length >= 3
      ? new Promise<Response>(() => {})
      : undefined,
  );
  await start(page, api);
  await picker(page).setInputFiles(big);
  await expect.poll(() => api.uploads.blockLog.length).toBeGreaterThanOrEqual(3);

  // Act
  await page.reload();
  api.uploads.faults = [];
  await expect(page.getByText('1 upload stopped when the tab closed.')).toBeVisible();
  await page.getByRole('button', { name: 'Select file for archive.bin' }).click();
  await picker(page).setInputFiles(big);

  // Assert
  await expect(page.getByText('archive.bin')).toBeVisible();
  await expect.poll(() => api.uploads.nodes.map((n) => n.name)).toEqual(['archive.bin']);
  const resentBlocks = api.uploads.blockLog.length - 10;
  expect(resentBlocks * 2 * MIB).toBeLessThanOrEqual(10 * MIB);
  expect(api.uploads.deleted).toEqual([]);
});

test('a changed file restarts from the start and says so', async ({ page }) => {
  // Arrange
  const api = new FakeApi({ blockDelayMs: 300 });
  const bytes = patternBytes(20 * MIB);
  const first = onDisk('archive.bin', bytes);
  await start(page, api);
  await picker(page).setInputFiles(first);
  await expect.poll(() => api.uploads.blockLog.length).toBeGreaterThanOrEqual(2);
  await page.reload();
  await expect(page.getByText('1 upload stopped when the tab closed.')).toBeVisible();
  const changed = onDisk('archive.bin', bytes, new Date('2026-02-03T04:05:06Z'));

  // Act
  await page.getByRole('button', { name: 'Select file for archive.bin' }).click();
  await picker(page).setInputFiles(changed);

  // Assert
  await expect(
    page.getByText('This file changed since last time, so it is uploading again from the start.'),
  ).toBeVisible();
  await expect.poll(() => api.uploads.nodes.map((n) => n.name)).toEqual(['archive.bin']);
  expect(api.uploads.deleted).toHaveLength(1);
  const sent = api.uploads.blockLog.slice(-10).map((block) => block.index);
  expect(sent.sort((a, b) => a - b)).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
});

test('a photo shows a placeholder first and its thumbnail once ready, without a reload', async ({
  page,
}) => {
  // Arrange
  const api = new FakeApi();
  const photo = onDisk('photo.jpg', Buffer.from('not really a jpeg, the thumbnail is the fake'));
  let loads = 0;
  page.on('load', () => (loads += 1));
  await start(page, api);
  await expect(page.getByText('This folder is empty')).toBeVisible();
  const loadsBefore = loads;

  // Act
  await picker(page).setInputFiles(photo);
  await expect.poll(() => api.uploads.nodes.length).toBe(1);
  const thumbnail = page.locator('img[src*="/thumbnail"]');
  await expect(thumbnail).toHaveCount(0);
  const uploaded = api.uploads.nodes[0];
  if (!uploaded) throw new Error('the photo was not committed');
  api.push(thumbStateBytes(uploaded.contentHash, 2));

  // Assert
  await expect(thumbnail.first()).toBeVisible();
  expect(loads).toBe(loadsBefore);
});

async function seedDownload(api: FakeApi, name: string) {
  const id = '0190cccc-0000-7000-8000-000000000001';
  const file = api.content.add(id, 3 * MIB, name);
  api.tree.add(api.tree.root, {
    node_id: id,
    name,
    kind: 'file',
    size: file.bytes.length,
    content_hash: fileHashOf(file.bytes),
  });
}

test('a download is checked in the browser and labelled verified', async ({ page }) => {
  // Arrange
  const api = new FakeApi();
  await seedDownload(api, 'report.bin');
  await start(page, api);
  await page.getByRole('button', { name: 'Actions for report.bin' }).click();

  // Act
  await page.getByRole('menuitem', { name: 'Download' }).click();

  // Assert
  await expect(page.getByText('Downloaded and checked in the browser.')).toBeVisible();
  expect(await savedSize(page, 'report.bin')).toBe(3 * MIB);
});

test('a download with a corrupted block is refused and saves no file', async ({ page }) => {
  // Arrange
  const api = new FakeApi();
  await seedDownload(api, 'report.bin');
  api.content.fault = { flipAt: 2 * MIB + 5 };
  await start(page, api);
  await page.getByRole('button', { name: 'Actions for report.bin' }).click();

  // Act
  await page.getByRole('menuitem', { name: 'Download' }).click();

  // Assert
  await expect(
    page.getByText(
      'Not saved: the downloaded bytes did not match the file on the server, so no file was kept as good.',
    ),
  ).toBeVisible();
  expect([null, 0]).toContain(await savedSize(page, 'report.bin'));
});
