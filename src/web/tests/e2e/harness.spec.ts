// AZ-3950: the web harness's own acceptance cases (AC-1, AC-2, AC-3, AC-5, AC-6). AC-4 (Safari) is the Safari runner
// (safari/run-safari.mjs) and its unit test (safari/results.test.ts).
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import {
  createFolderInUi,
  downloadFromViewer,
  entry,
  notice,
  openFilesPage,
  rootId,
  seedFolder,
  serverChildren,
} from './harness/app';
import { waitPurged } from './harness/accounts';
import { expect, origin, test } from './harness/fixtures';
import { HeapSampler } from './harness/heap';
import { probeUrl } from './harness/probes';

const MIB = 1024 * 1024;
const HEAP_ALLOCATED = 64 * MIB;
const HEAP_RISE_MIN = 64e6; // AC-3: "rises by at least 64 MB"
const HEAP_BACK_MAX = 16 * MIB; // "falls back": within 16 MiB of the baseline after the release
const HEAP_INTERVAL_MS = 5000;

test.describe('AC-1 smoke', () => {
  test('AC-1 smoke: sign in through mock-idp and list the root folder in a fresh context', async ({
    page,
    account,
  }) => {
    // Arrange
    expect(await page.context().cookies(), 'a context starts with cookies').toEqual([]);
    await account.signIn(page);
    const name = `smoke-${account.subject}`;
    await seedFolder(page, name);

    // Act
    await openFilesPage(page);

    // Assert
    await expect(entry(page, name)).toBeVisible();
  });
});

test.describe('AC-2 fault injection', () => {
  test('AC-2 an answered 507 reaches the page with its problem body', async ({
    page,
    account,
    faults,
  }) => {
    // Arrange
    await account.signIn(page);
    const problem = { status: 507, code: 'quota_exceeded', title: 'Storage quota reached' };
    const rule = await faults.answer({ method: 'POST', path: '/api/v1/nodes' }, problem, {}, 1);
    await openFilesPage(page);
    const answered = page.waitForResponse(
      (r) => r.url() === `${origin}/api/v1/nodes` && r.request().method() === 'POST',
    );

    // Act
    await createFolderInUi(page, 'never-made');
    const response = await answered;

    // Assert
    expect(rule.hits).toHaveLength(1);
    expect([response.status(), await response.json()]).toEqual([
      507,
      { type: 'about:blank', ...problem },
    ]);
    await expect(notice(page, 'Storage quota reached.')).toBeVisible();
    expect(await serverChildren(page, await rootId(page))).not.toContain('never-made');
  });

  test('AC-2 a dropped answer: the server handles the request, the page gets no response', async ({
    page,
    account,
    faults,
    logs,
  }) => {
    // Arrange
    await account.signIn(page);
    const rule = await faults.dropAfterSend({ method: 'POST', path: '/api/v1/nodes' }, 1);
    await openFilesPage(page);

    // Act
    await createFolderInUi(page, 'made-unseen');

    // Assert
    await expect(notice(page, 'Cannot reach the server.')).toBeVisible();
    expect(rule.hits.map((h) => h.serverStatus)).toEqual([201]);
    expect(await serverChildren(page, await rootId(page))).toContain('made-unseen');
    const sent = logs.net.filter((e) => e.method === 'POST' && e.url.pathname === '/api/v1/nodes');
    expect(sent).toHaveLength(1);
    expect(sent[0]!.failure).not.toBeNull();
    expect(await sent[0]!.request.response()).toBeNull();
  });
});

test.describe('AC-3 heap sampler', () => {
  test('AC-3 heap series rises by 64 MB and falls back (Chromium CDP, Firefox memory report)', async ({
    page,
    account,
    probes,
    heap,
    engine,
  }, testInfo) => {
    test.setTimeout(240_000);
    // Arrange
    await account.signIn(page);
    await probes();
    await page.goto(probeUrl('heap.html'));
    const source = await heap();
    test.skip(
      source === null,
      `NOT-RUN(NO-SERVICE): no heap source for ${engine} in the browsers container`,
    );
    const sampler = new HeapSampler(source!, HEAP_INTERVAL_MS);
    // The baseline is taken after a full collection: the page load leaves garbage that a later collection removes.
    await source!.collectGarbage();
    sampler.start();
    await expect.poll(() => sampler.samples.length, { timeout: 30_000 }).toBeGreaterThanOrEqual(2);
    const baseline = Math.max(...sampler.samples.map((s) => s.bytes));

    // Act
    const allocated = await page.evaluate(() =>
      (globalThis as unknown as HeapProbe).heapProbe.allocate(),
    );
    const heldFrom = sampler.samples.length;
    await expect
      .poll(() => sampler.samples.length - heldFrom, { timeout: 30_000 })
      .toBeGreaterThanOrEqual(2);
    await page.evaluate(() => (globalThis as unknown as HeapProbe).heapProbe.release());
    await sampler.collectGarbage();
    const releasedFrom = sampler.samples.length;
    await expect
      .poll(() => sampler.samples.length - releasedFrom, { timeout: 30_000 })
      .toBeGreaterThanOrEqual(2);
    await sampler.stop();

    // Assert
    const samples = sampler.samples;
    const peak = Math.max(...samples.slice(heldFrom, releasedFrom).map((s) => s.bytes));
    const after = samples[samples.length - 1]!.bytes;
    const series = {
      engine,
      source: source!.source,
      interval_ms: HEAP_INTERVAL_MS,
      allocated,
      baseline,
      peak,
      after,
      samples,
    };
    await testInfo.attach('measurement', {
      body: JSON.stringify(series),
      contentType: 'application/json',
    });
    expect(allocated).toBe(HEAP_ALLOCATED);
    expect(peak - baseline, 'the series rises by at least 64 MB').toBeGreaterThanOrEqual(
      HEAP_RISE_MIN,
    );
    expect(after - baseline, 'the series falls back after the release').toBeLessThanOrEqual(
      HEAP_BACK_MAX,
    );
  });
});

interface HeapProbe {
  heapProbe: { allocate(): number; release(): void };
}

// Two tests in a row: the second sees another account and a fresh context, and the first one's account and download
// are gone (the fixtures purge the account through e2e-ctl and delete the download folder).
test.describe('AC-5 isolation and teardown', () => {
  test.describe.configure({ mode: 'serial' });
  let first: { accountId: string; downloadDir: string; downloadPath: string } | null = null;

  test('AC-5 first test: an account, a file and its download', async ({
    page,
    account,
    downloads,
  }, testInfo) => {
    // Arrange: the source lives in the test's output folder, so only the download can put a file in downloads.dir.
    const accountId = await account.signIn(page);
    const bytes = Buffer.from(Array.from({ length: 4096 }, (_, i) => (i * 31) % 251));
    const file = testInfo.outputPath('source.bin');
    writeFileSync(file, bytes);
    expect(readdirSync(downloads.dir)).toEqual([]);
    await openFilesPage(page);

    // Act
    await page.getByLabel('Choose files to upload').setInputFiles(file);
    await expect(entry(page, 'source.bin')).toBeVisible();
    const download = page.waitForEvent('download');
    // The viewer's Download is a plain download link (the row menu's Download is the checked path).
    await downloadFromViewer(page, 'source.bin');
    const downloadPath = await downloads.save(await download);

    // Assert
    expect(downloadPath.startsWith(downloads.dir)).toBe(true);
    expect(
      readFileSync(downloadPath).equals(bytes),
      'the saved download has the uploaded bytes',
    ).toBe(true);
    first = { accountId, downloadDir: downloads.dir, downloadPath };
  });

  test('AC-5 second test: another account, a fresh context, the first one gone', async ({
    page,
    account,
    context,
    harness,
  }) => {
    test.skip(first === null, 'the first test of the pair did not finish');
    // Arrange
    const cookiesAtStart = await context.cookies();
    await page.goto('/login');
    const storageAtStart = await page.evaluate(() => [localStorage.length, sessionStorage.length]);

    // Act
    const accountId = await account.signIn(page);
    const left = await waitPurged(harness.ctl, [first!.accountId]);

    // Assert
    expect(cookiesAtStart).toEqual([]);
    expect(storageAtStart).toEqual([0, 0]);
    expect(accountId).not.toBe(first!.accountId);
    expect(left, 'the first account is still listed by the operator').toEqual([]);
    expect(existsSync(first!.downloadPath) || existsSync(first!.downloadDir)).toBe(false);
  });
});

test.describe('AC-6 collectors', () => {
  test('AC-6 the collectors report a seeded CSP violation, a foreign host and an injected frame', async ({
    page,
    account,
    probes,
    logs,
  }) => {
    // Arrange
    await account.signIn(page);
    await probes();

    // Act
    await page.goto(probeUrl('csp.html'));
    await expect(page.locator('body[data-probe-ready="true"]')).toBeVisible();
    await expect.poll(() => logs.csp.length).toBeGreaterThanOrEqual(1);
    await expect.poll(() => logs.frames().length).toBeGreaterThanOrEqual(1);
    const ranInline = await page.evaluate(
      () => (globalThis as { inlineScriptRan?: boolean }).inlineScriptRan ?? false,
    );
    await page.locator('#third-party').click({ noWaitAfter: true });
    await expect.poll(() => logs.foreignHosts(origin)).toContain('third-party.test');

    // Assert
    expect(ranInline).toBe(false);
    expect(logs.csp.map((v) => v.directive.replace(/-elem$/, ''))).toContain('script-src');
    expect(logs.frames().map((f) => [f.tag, f.src])).toContainEqual(['iframe', 'about:blank']);
  });
});
