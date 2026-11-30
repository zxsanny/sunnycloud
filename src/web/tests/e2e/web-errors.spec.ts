// AZ-3935's error legs on the web harness (AZ-3950, "Carried from AZ-3935"): IT-16-14 (AC-3 of AZ-3935: the mapped UI
// per code, through the fault rules) and FT-P-79 steps 3 to 5 (AC-4, AC-5: nothing sent after a 426; the request id of
// a listing that failed with the database stopped, then the listing back after the start).
import type { Page } from '@playwright/test';
import {
  createFolderInUi,
  entry,
  filesRegion,
  folderLoaded,
  notice,
  openFilesPage,
  seedFolder,
} from './harness/app';
import { expect, origin, test } from './harness/fixtures';

const CREATE = { method: 'POST', path: '/api/v1/nodes' };
const CHILDREN = {
  method: 'GET',
  path: (p: string) => /^\/api\/v1\/nodes\/[^/]+\/children$/.test(p),
};
const RENEWAL = { method: 'POST', path: '/api/v1/auth/session-renewals' };
const RECOVERY_MS = 60_000; // FT-P-79 step 5: the listing within 60 s of the database accepting connections

async function signedInOnFiles(
  page: Page,
  account: { signIn(page: Page): Promise<string> },
): Promise<void> {
  await account.signIn(page);
  await openFilesPage(page);
}

test.describe('IT-16-14 error handling by code', () => {
  test('IT-16-14 401: the page returns to the sign-in page', async ({ page, account, faults }) => {
    // Arrange: an ended session. A lone 401 is renewed and repeated by the client (lib/api/renewal.ts), so the
    // renewal is refused too, as the server refuses it once the session is gone.
    await signedInOnFiles(page, account);
    const unauthenticated = { status: 401, code: 'unauthenticated', title: 'Sign in again' };
    await faults.answer(CHILDREN, unauthenticated);
    const renewal = await faults.answer(RENEWAL, unauthenticated);

    // Act
    await page.reload();

    // Assert
    await expect(page).toHaveURL(/\/login\?return=/);
    await expect(page.getByRole('heading', { name: 'Sign in to sunnycloud' })).toBeVisible();
    await expect(notice(page, 'Your session ended.')).toBeVisible();
    expect(renewal.hits.length).toBeGreaterThanOrEqual(1);
  });

  test('IT-16-14 426: the upgrade message with the server text, and nothing sent after it (FT-P-79 step 3, client)', async ({
    page,
    account,
    faults,
    logs,
  }) => {
    // Arrange
    await signedInOnFiles(page, account);
    const title = 'This web app is older than the server accepts';
    const rule = await faults.answer(CREATE, {
      status: 426,
      code: 'upgrade_required',
      title,
      min_version: '99.0.0',
    });
    await createFolderInUi(page, 'after-426');
    await expect(notice(page, 'A newer version of sunnycloud is required.')).toBeVisible();
    const sentBefore = logs.apiRequests(origin).length;

    // Act
    await page.getByRole('button', { name: 'Create', exact: true }).click();
    // A client route of the app shell that loads data of its own (the account page).
    await page.getByRole('link', { name: 'Account', exact: true }).first().click();
    await expect(page).toHaveURL(/\/account$/);

    // Assert
    await expect(page.getByText(`${title}. Reload the page to update the web app.`)).toBeVisible();
    await expect(page.getByRole('button', { name: 'Reload' })).toBeVisible();
    expect(rule.hits).toHaveLength(1);
    expect(
      logs
        .apiRequests(origin)
        .slice(sentBefore)
        .map((e) => `${e.method} ${e.url.pathname}`),
    ).toEqual([]);
  });

  test('IT-16-14 429: the retry-after of 7 s is shown', async ({ page, account, faults }) => {
    // Arrange
    await signedInOnFiles(page, account);
    await faults.answer(
      CREATE,
      { status: 429, code: 'rate_limited', title: 'Too many requests' },
      { 'Retry-After': '7' },
      1,
    );

    // Act
    await createFolderInUi(page, 'after-429');

    // Assert
    await expect(notice(page, 'Too many requests.')).toBeVisible();
    await expect(page.getByText(/Try again in [1-7] seconds?\./)).toBeVisible();
  });

  test('IT-16-14 507: the quota message with the account numbers', async ({
    page,
    account,
    faults,
  }) => {
    // Arrange
    await signedInOnFiles(page, account);
    await faults.answer(
      CREATE,
      { status: 507, code: 'quota_exceeded', title: 'Storage quota reached' },
      {},
      1,
    );

    // Act
    await createFolderInUi(page, 'after-507');

    // Assert
    await expect(notice(page, 'Storage quota reached.')).toBeVisible();
    await expect(
      page.getByText(/You use .+ of .+\. Delete files or ask your administrator for more space\./),
    ).toBeVisible();
  });

  test('IT-16-14 500: the generic message with the request id r-9', async ({
    page,
    account,
    faults,
  }) => {
    // Arrange
    await signedInOnFiles(page, account);
    await faults.answer(
      CREATE,
      { status: 500, code: 'internal', title: 'Internal error' },
      { 'X-Request-Id': 'r-9' },
      1,
    );

    // Act
    await createFolderInUi(page, 'after-500');

    // Assert
    await expect(notice(page, 'Something went wrong on the server.')).toBeVisible();
    await expect(page.getByText('r-9', { exact: true })).toBeVisible();
  });
});

test.describe('FT-P-79 web error messages', () => {
  test('FT-P-79 step 3 server half: a raised minimum client version answers the web app 426', async () => {
    test.skip(
      true,
      'NOT-RUN(NO-SERVICE): the server refuses to start with min_client_version set, because the update_url it ' +
        'requires has no config key yet (src/components/11_http_api/src/version/gate.rs:69, src/server/src/serve/http.rs:51: update_url None; server_info.md open point 2); ' +
        'the client half (no request after a 426) runs in IT-16-14 426 through the fault rule',
    );
  });

  test('FT-P-79 steps 4-5 (group X): the request id of a listing failed with the database stopped, then the listing back', async ({
    page,
    account,
    harness,
    logs,
  }) => {
    test.setTimeout(240_000);
    // Arrange
    await account.signIn(page);
    const name = 'outage-folder';
    await seedFolder(page, name);
    await openFilesPage(page);
    await harness.ctl.call('db-outage', { op: 'stop' });
    let restarted = false;
    try {
      const sentBefore = logs.apiRequests(origin).length;

      // Act
      await page.reload();
      await expect(page.getByText('This folder could not be loaded.')).toBeVisible();
      await expect(notice(page, 'Something went wrong on the server.')).toBeVisible();
      // Requests keep failing while the database is down (the realtime channel's first-page reload among them), so
      // the notice follows the newest failure: wait until it shows the last failed answer's id, read both together.
      let failed: Failed[] = [];
      let bodyText = '';
      await expect
        .poll(async () => {
          failed = await failedResponses(logs.apiRequests(origin).slice(sentBefore));
          bodyText = await page.locator('body').innerText();
          const lastId = failed.at(-1)?.requestId;
          return lastId !== undefined && bodyText.includes(lastId);
        })
        .toBe(true);
      const last = failed[failed.length - 1];
      await harness.ctl.call('db-outage', { op: 'start' });
      restarted = true;
      const accepting = Date.now();
      await expect(async () => {
        await page.reload();
        await folderLoaded(page);
        await expect(entry(page, name)).toBeVisible({ timeout: 2000 });
      }).toPass({ timeout: RECOVERY_MS, intervals: [1000, 2000] });
      const recoveredMs = Date.now() - accepting;

      // Assert
      const listing = failed.filter((f) =>
        /^\/api\/v1\/nodes\/(root|[^/]+\/children)$/.test(f.path),
      );
      expect(
        listing.length,
        `failed listing requests among ${JSON.stringify(failed)}`,
      ).toBeGreaterThan(0);
      expect(last?.requestId, 'the failed answer carries X-Request-Id').toBeTruthy();
      expect(bodyText, 'the notice shows the request id of the last failed answer').toContain(
        last!.requestId,
      );
      expect(bodyText).not.toMatch(/"code"|"status"|problem\+json|\bat \S+:\d+:\d+/);
      expect(recoveredMs).toBeLessThanOrEqual(RECOVERY_MS);
      expect(logs.pageErrors).toEqual([]);
      await expect(filesRegion(page)).toBeVisible();
    } finally {
      if (!restarted) await harness.ctl.call('db-outage', { op: 'start' });
    }
  });
});

interface Failed {
  path: string;
  status: number;
  requestId: string | undefined;
}

async function failedResponses(
  entries: { request: import('@playwright/test').Request; url: URL }[],
): Promise<Failed[]> {
  const out: Failed[] = [];
  for (const entry of entries) {
    const response = await entry.request.response();
    if (response && response.status() >= 500) {
      out.push({
        path: entry.url.pathname,
        status: response.status(),
        requestId: response.headers()['x-request-id'],
      });
    }
  }
  return out;
}
