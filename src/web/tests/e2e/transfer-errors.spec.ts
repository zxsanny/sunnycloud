// AZ-3939 on the web harness: IT-16-7 / FT-P-79 step 1 (AC-4, typed upload errors per job, the 507 quota notice)
// and AC-8 (the transfers panel follows the progress store: running, finished and failed rows, dismiss).
import type { Page } from '@playwright/test';
import { filesRegion, openFilesPage, rootId, serverChildren } from './harness/app';
import { formatBytes } from '../../src/lib/format/bytes';
import { expect, test } from './harness/fixtures';

const BATCH = { method: 'POST', path: '/api/v1/commits:batch' };

/** Each refusal of the commit as the server words it (sc_error status and code), and the row's message. */
const ERRORS = [
  { code: 'invalid_name', status: 422, text: 'This file name is not allowed.' },
  { code: 'quota_exceeded', status: 507, text: 'Storage quota reached.' },
  { code: 'size_too_large', status: 413, text: 'This file is larger than the server accepts.' },
  {
    code: 'session_cap_exceeded',
    status: 409,
    text: 'Too many uploads are open. Try again when some have finished.',
  },
  { code: 'free_space_floor', status: 507, text: 'The server is almost out of disk space.' },
  { code: 'parent_not_found', status: 404, text: 'The folder no longer exists.' },
  { code: 'account_not_active', status: 403, text: 'This account is not active.' },
];
/** A 5xx refusal is retried (transient), so the fault answers every attempt (`BATCH_ATTEMPTS`). */
const ATTEMPTS = 3;

function pick(page: Page, name: string) {
  return filesRegion(page)
    .getByLabel('Choose files to upload')
    .setInputFiles({ name, mimeType: 'text/plain', buffer: Buffer.from(`${name}\n`) });
}

function row(page: Page, name: string) {
  return page
    .getByRole('complementary', { name: /^Transfers/ })
    .getByRole('listitem')
    .filter({ has: page.getByText(name, { exact: true }) });
}

test('IT-16-7 AC-4: each refused upload shows its own message, the next upload still completes, a 507 shows the quota of the account', async ({
  page,
  account,
  faults,
}) => {
  test.setTimeout(240_000);
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);
  const root = await rootId(page);

  for (const error of ERRORS) {
    // Act
    await faults.answer(
      BATCH,
      { status: error.status, code: error.code, title: error.code },
      {},
      error.status >= 500 ? ATTEMPTS : 1,
    );
    await pick(page, `${error.code}.txt`);
    await expect(row(page, `${error.code}.txt`)).toContainText(`Not uploaded: ${error.text}`, {
      timeout: 30_000,
    });
    // Assert (507): the notice gives used and limit of the quota view (`GET /accounts/me/quota`, in the page's
    // formatting), read now: the next upload changes `used`, and the sidebar meter is read once per page load.
    if (error.code === 'quota_exceeded') {
      const quota = (await (await page.request.get('/api/v1/accounts/me/quota')).json()) as {
        used: number;
        effective_limit: number;
      };
      await expect(
        page.getByRole('alert').filter({ hasText: 'Storage quota reached.' }),
      ).toContainText(
        `You use ${formatBytes(quota.used)} of ${formatBytes(quota.effective_limit)}.`,
      );
    }
    await pick(page, `ok-after-${error.code}.txt`);
    await expect(
      row(page, `ok-after-${error.code}.txt`).getByRole('button', { name: /^Dismiss/ }),
    ).toBeVisible({ timeout: 30_000 });
  }

  // Assert: every row kept its own message; only the files that were not refused exist.
  for (const error of ERRORS) {
    await expect(row(page, `${error.code}.txt`)).toContainText(`Not uploaded: ${error.text}`);
  }
  expect((await serverChildren(page, root)).sort()).toEqual(
    ERRORS.map((e) => `ok-after-${e.code}.txt`).sort(),
  );
});

test('AC-8: the panel shows running, finished and failed jobs with their lines, and a dismissed row leaves alone', async ({
  page,
  account,
  faults,
}) => {
  test.setTimeout(120_000);
  // Arrange: one refused file, one finished file, one large file whose blocks wait at the browser.
  await account.signIn(page);
  await openFilesPage(page);
  await faults.answer(BATCH, { status: 422, code: 'invalid_name', title: 'invalid_name' }, {}, 1);
  await pick(page, 'refused.txt');
  await expect(row(page, 'refused.txt')).toContainText(
    'Not uploaded: This file name is not allowed.',
  );
  await pick(page, 'finished.txt');
  await expect(
    row(page, 'finished.txt').getByRole('button', { name: 'Dismiss finished.txt' }),
  ).toBeVisible({ timeout: 30_000 });
  // The blocks never get an answer, so the upload stays running (only clicks follow while they are held).
  await page.route(/\/api\/v1\/uploads\/[^/]+\/blocks\/\d+$/, () => new Promise<void>(() => {}));
  await filesRegion(page)
    .getByLabel('Choose files to upload')
    .setInputFiles({
      name: 'large.bin',
      mimeType: 'application/octet-stream',
      buffer: Buffer.alloc(3 * 1024 * 1024, 5),
    });
  const large = row(page, 'large.bin');
  await expect(large.getByRole('progressbar', { name: 'large.bin uploaded' })).toBeVisible({
    timeout: 30_000,
  });
  await expect(large).toContainText(/of 3(\.\d)? MB/);

  // Act
  await row(page, 'refused.txt').getByRole('button', { name: 'Dismiss refused.txt' }).click();

  // Assert
  await expect(row(page, 'refused.txt')).toHaveCount(0);
  await expect(row(page, 'finished.txt')).toHaveCount(1);
  await expect(large.getByRole('button', { name: 'Cancel large.bin' })).toBeVisible();
});
