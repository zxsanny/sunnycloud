// AZ-3939 AC-5 / PT-16-4 on the web harness: folder picks of 10,000 and 100,000 tiny files keep at most 200 `File`
// objects in flight (Chromium heap snapshot), start their first upload in time and keep the heap within bounds; a pick
// of 100,001 files is refused with TooManyFiles and uploads nothing.
//
// Bounds: PT-16-4 as restated by the owner 2026-11-11 (`_docs/02_document/components/16_web_app/tests.md` PT-16-4).
// - 10,000 files: first upload within 5 s (failure above 15 s); heap at most 150 MB (failure above 300 MB), on the
//   harness's heap source (the page's JS heap in Chromium, the window, worker and JS memory of the Firefox processes).
// - 100,000 files: first upload within 15 s (failure above 30 s); browser memory of all processes at most 1.5 GB
//   (failure above 3 GB). The harness has no all-process sampler, so that bound is NOT-RUN; the heap source is only
//   checked against the 3 GB failure line (a part of the browser above it means the whole is above it too).
// Every number goes to `metrics.json` as a measurement.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Page, Route } from '@playwright/test';
import { filesRegion, openFilesPage } from './harness/app';
import { expect, origin, test } from './harness/fixtures';
import { HeapSampler } from './harness/heap';

const FILES = 100_000;
const IN_FLIGHT = 200;
const MB = 1024 * 1024;

interface Leg {
  files: number;
  dir: () => string;
  firstUploadTargetMs: number;
  firstUploadFailMs: number;
  heapTargetBytes: number;
  heapFailBytes: number;
  /** Bounds this leg cannot measure with the harness (NOT-RUN annotations). */
  notMeasured: string[];
}
const STAGE = /^\/api\/v1\/staged-uploads\/[0-9a-f-]{36}$/;

let disk = '';
let folder = '';
let folder10k = '';
let extra = '';

function tinyFolder(name: string, count: number): string {
  const dir = join(disk, name);
  mkdirSync(dir);
  for (let i = 0; i < count; i += 1) writeFileSync(join(dir, `t-${i}.txt`), String(i % 10));
  return dir;
}

test.beforeAll(() => {
  disk = mkdtempSync(join(tmpdir(), 'az3939-pt-'));
  folder = tinyFolder('tiny', FILES);
  folder10k = tinyFolder('tiny10k', 10_000);
  extra = join(disk, 'one-more.txt');
  writeFileSync(extra, 'x');
});

test.afterAll(() => {
  if (disk !== '') rmSync(disk, { recursive: true, force: true });
});

/** The `File` objects of the page's JS heap: a Chromium heap snapshot (taken after a full collection). */
async function fileObjects(page: Page): Promise<number> {
  const cdp = await page.context().newCDPSession(page);
  const chunks: string[] = [];
  cdp.on('HeapProfiler.addHeapSnapshotChunk', (event) => chunks.push(event.chunk));
  await cdp.send('HeapProfiler.takeHeapSnapshot', { reportProgress: false });
  await cdp.detach();
  const snapshot = JSON.parse(chunks.join('')) as {
    snapshot: { meta: { node_fields: string[]; node_types: [string[]] } };
    nodes: number[];
    strings: string[];
  };
  const fields = snapshot.snapshot.meta.node_fields;
  const types = snapshot.snapshot.meta.node_types[0];
  const nameAt = fields.indexOf('name');
  const typeAt = fields.indexOf('type');
  let count = 0;
  for (let at = 0; at < snapshot.nodes.length; at += fields.length) {
    const isObject = types[snapshot.nodes[at + typeAt]!] === 'object';
    if (isObject && snapshot.strings[snapshot.nodes[at + nameAt]!] === 'File') count += 1;
  }
  return count;
}

const LEGS: Leg[] = [
  {
    files: 10_000,
    dir: () => folder10k,
    firstUploadTargetMs: 5_000,
    firstUploadFailMs: 15_000,
    heapTargetBytes: 150 * MB,
    heapFailBytes: 300 * MB,
    notMeasured: [],
  },
  {
    files: FILES,
    dir: () => folder,
    firstUploadTargetMs: 15_000,
    firstUploadFailMs: 30_000,
    heapTargetBytes: 1536 * MB,
    heapFailBytes: 3072 * MB,
    notMeasured: [
      'browser memory of all processes (1.5 GB, failure above 3 GB): the harness samples only its heap source',
    ],
  },
];

for (const leg of LEGS) {
  const count = new Intl.NumberFormat('en-US').format(leg.files);
  test(`PT-16-4 AC-5: ${count} picked files: at most 200 File objects in flight, first upload and heap within bounds`, async ({
    page,
    account,
    logs,
    heap,
    engine,
  }, testInfo) => {
    test.setTimeout(300_000);
    // Arrange: batches wait at the browser until released, so no file ends and the in-flight count is exact.
    await account.signIn(page);
    await openFilesPage(page);
    const source = await heap();
    test.skip(source === null, `NOT-RUN(NO-SERVICE): no heap source for ${engine}`);
    const sampler = new HeapSampler(source!, 1000);
    await source!.collectGarbage();
    sampler.start();
    let release: () => void = () => {};
    const released = new Promise<void>((resolve) => (release = resolve));
    await page.route('**/api/v1/commits:batch', async (route: Route) => {
      await released;
      await route.continue();
    });
    const firstUpload = page.context().waitForEvent('request', {
      predicate: (request) => STAGE.test(new URL(request.url()).pathname),
      timeout: leg.firstUploadFailMs + 60_000,
    });

    // Act
    const pickedAt = Date.now();
    await filesRegion(page).getByLabel('Choose a folder to upload').setInputFiles(leg.dir());
    await firstUpload;
    const firstUploadMs = Date.now() - pickedAt;
    const staged = () =>
      logs.net.filter(
        (e) => e.url.origin === origin && e.method === 'PUT' && STAGE.test(e.url.pathname),
      ).length;
    await expect.poll(staged, { timeout: 60_000 }).toBe(IN_FLIGHT);
    const inFlight = engine === 'chromium' ? await fileObjects(page) : null;
    release();
    // Let the queue run for a while, then cancel the rest (the uploads themselves are not the target here).
    await expect.poll(staged, { timeout: 60_000 }).toBeGreaterThan(IN_FLIGHT * 3);
    const name = leg.dir().split('/').pop() ?? '';
    await page
      .getByRole('complementary', { name: /^Transfers/ })
      .getByRole('button', { name: `Cancel ${name} · ${count} files` })
      .click();
    await sampler.stop();

    // Assert
    const peak = Math.max(...sampler.samples.map((s) => s.bytes));
    await testInfo.attach('measurement', {
      contentType: 'application/json',
      body: JSON.stringify({
        engine,
        files: leg.files,
        firstUploadMs,
        firstUploadTargetMs: leg.firstUploadTargetMs,
        heapPeakBytes: peak,
        heapTargetBytes: leg.heapTargetBytes,
        heapSource: source!.source,
        fileObjectsInFlight: inFlight,
      }),
    });
    for (const description of leg.notMeasured)
      testInfo.annotations.push({ type: 'NOT-RUN(NO-SERVICE)', description });
    if (inFlight === null) {
      testInfo.annotations.push({
        type: 'NOT-RUN(NO-SERVICE)',
        description: `File object count: no heap snapshot in ${engine} (CDP is Chromium only)`,
      });
    } else {
      expect(inFlight).toBeLessThanOrEqual(IN_FLIGHT);
    }
    expect(firstUploadMs).toBeLessThanOrEqual(leg.firstUploadFailMs);
    expect(peak).toBeLessThanOrEqual(leg.heapFailBytes);
  });
}

test('AC-5: a pick of 100,001 files is refused with TooManyFiles and its message, and nothing uploads', async ({
  page,
  account,
  logs,
}) => {
  test.setTimeout(300_000);
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);
  const paths = Array.from({ length: FILES }, (_, i) => join(folder, `t-${i}.txt`));

  // Act
  await filesRegion(page)
    .getByLabel('Choose files to upload')
    .setInputFiles([...paths, extra]);

  // Assert
  await expect(
    filesRegion(page).getByText(
      'This selection has 100,001 files. The web client takes at most 100,000 files at once. For larger folders use the desktop client.',
    ),
  ).toBeVisible({ timeout: 60_000 });
  expect(logs.net.filter((e) => e.url.origin === origin && STAGE.test(e.url.pathname))).toEqual([]);
});
