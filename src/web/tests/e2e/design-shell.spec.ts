// AZ-3956 (design system) browser cases, part 2: the shell per width (AC-7) and the notice banners (AC-8), in
// Chromium and Firefox against the api image's bundle behind the release Caddyfile. Every case fails on a CSP
// violation (afterEach). Part 1 is design.spec.ts.
import type { Page } from '@playwright/test';
import {
  createFolderInUi,
  entry,
  folderLoaded,
  notice,
  openFilesPage,
  openRowMenu,
  uploadInUi,
} from './harness/app';
import { box, signInAsAdmin, tokenValue } from './harness/design';
import { expect, origin, test } from './harness/fixtures';

const CREATE = { method: 'POST', path: '/api/v1/nodes' };
const ADMIN_TABS = ['Users', 'Invites', 'Quotas', 'Health'];

test.afterEach(async ({ logs }) => {
  expect(logs.csp, 'securitypolicyviolation events').toEqual([]);
});

const WIDTHS = [375, 768, 1024, 1280];

async function checkShell(page: Page, admin: boolean): Promise<string[]> {
  const issues: string[] = [];
  const main = page.getByRole('complementary', { name: 'Main' });
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/');
    await folderLoaded(page);
    if (width === 375) {
      if (await main.isVisible()) issues.push('375: the Main aside is visible');
      const toggle = await box(page, page.getByRole('button', { name: 'Open navigation' }));
      if (toggle.width < 44 || toggle.height < 44)
        issues.push(`375: toggle ${toggle.width}x${toggle.height}`);
      await page.getByRole('button', { name: 'Open navigation' }).click();
      const drawer = page.getByRole('dialog', { name: 'Navigation' });
      for (const link of await drawer.getByRole('link').all()) {
        const b = await box(page, link);
        // Half a pixel of room: Firefox lays out a 44 px link as 43.99997 px (sub-pixel rounding).
        if (b.height < 43.5)
          issues.push(`375: drawer link ${await link.textContent()} ${b.height}px`);
      }
      if ((await drawer.getByRole('navigation', { name: 'Admin' }).count()) !== (admin ? 1 : 0))
        issues.push('375: admin nav in the drawer');
      await page.keyboard.press('Escape');
      if (await drawer.isVisible()) issues.push('375: Escape left the drawer open');
      await page.getByRole('button', { name: 'Open navigation' }).click();
      await page.setViewportSize({ width: 800, height: 900 });
      await expect(drawer).toBeHidden();
      continue;
    }
    const aside = await box(page, main);
    const expected = width === 768 ? 72 : 248;
    if (Math.abs(aside.width - expected) > 1)
      issues.push(`${width}: aside ${aside.width}px, not ${expected}`);
    const files = main.getByRole('link', { name: 'Files', exact: true });
    if ((await files.count()) !== 1) issues.push(`${width}: no Files link by name`);
    if (width === 768) {
      const label = await files.locator('span').evaluate((s) => s.getBoundingClientRect().width);
      if (label > 1) issues.push(`768: the link label is visible (${label}px)`);
    } else {
      const bar = await main.locator('a[aria-current="page"]').evaluate((a) => {
        const s = getComputedStyle(a, '::before');
        return { width: s.width, color: s.backgroundColor };
      });
      const sun = await tokenValue(page, '--sun', 'background-color');
      if (bar.width !== '3px' || bar.color !== sun)
        issues.push(`${width}: current bar ${bar.width} ${bar.color}, not 3px ${sun}`);
    }
    const adminNav = main.getByRole('navigation', { name: 'Admin' });
    if ((await adminNav.count()) !== (admin ? 1 : 0))
      issues.push(`${width}: admin nav count ${await adminNav.count()}`);
    if (admin) {
      for (const tab of ADMIN_TABS)
        if ((await adminNav.getByRole('link', { name: tab, exact: true }).count()) !== 1)
          issues.push(`${width}: no ${tab}`);
    }
  }
  return issues;
}

for (const role of ['admin', 'user'] as const) {
  test(`AC-7 the shell at 375, 768, 1024 and 1280 px as ${role}`, async ({ page, account }) => {
    test.setTimeout(180_000);
    // Arrange
    if (role === 'admin') await signInAsAdmin(page);
    else await account.signIn(page);

    // Act
    const issues = await checkShell(page, role === 'admin');
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto('/');
    await folderLoaded(page);
    const quota = (await (await page.request.get('/api/v1/accounts/me/quota')).json()) as {
      used: number;
      effective_limit: number;
    };
    const meter = page
      .getByRole('complementary', { name: 'Main' })
      .getByRole('progressbar', { name: 'Storage used' });
    await page.setViewportSize({ width: 1920, height: 900 });
    const content = await page
      .getByRole('main')
      .locator(':scope > div')
      .first()
      .evaluate((d) => d.getBoundingClientRect().width);

    // Assert
    expect(issues).toEqual([]);
    await expect(meter).toHaveAttribute(
      'aria-valuenow',
      String(Math.round((quota.used / quota.effective_limit) * 100)),
    );
    await expect(page.getByRole('complementary', { name: 'Main' })).toContainText(/\S+ of \S+/);
    expect(content).toBeLessThanOrEqual(1440);
  });
}

test('AC-7 at 375 px: a drawer closed by a resize leaves the share dialog working; transfers sit at the bottom', async ({
  page,
  account,
}) => {
  // Arrange
  await account.signIn(page);
  await page.setViewportSize({ width: 375, height: 812 });
  await openFilesPage(page);
  await uploadInUi(page, 'mobile.txt', Buffer.from('mobile\n'));
  await expect(entry(page, 'mobile.txt')).toBeVisible();
  const transfers = await box(page, page.getByRole('complementary', { name: 'Transfers' }));

  // Act
  await page.getByRole('button', { name: 'Open navigation' }).click();
  await page.setViewportSize({ width: 800, height: 812 });
  await expect(page.getByRole('dialog', { name: 'Navigation' })).toBeHidden();
  await (await openRowMenu(page, 'mobile.txt')).getByRole('menuitem', { name: 'Share…' }).click();

  // Assert
  expect([
    transfers.x,
    Math.round(transfers.width),
    Math.round(transfers.y + transfers.height),
  ]).toEqual([0, 375, 812]);
  await expect(page.getByRole('dialog', { name: /^Share / })).toBeVisible();
});

test.describe('AC-8 notice banners', () => {
  test('AC-8 426: a warning alert with a Reload that reloads', async ({
    page,
    account,
    faults,
  }) => {
    // Arrange
    await account.signIn(page);
    await openFilesPage(page);
    await faults.answer(
      CREATE,
      { status: 426, code: 'upgrade_required', title: 'Update the app' },
      {},
      1,
    );
    const warning = await tokenValue(page, '--warning-bg', 'background-color');

    // Act
    await createFolderInUi(page, 'banner-426');
    const alert = page
      .getByRole('alert')
      .filter({ hasText: 'A newer version of sunnycloud is required.' });
    await expect(alert).toBeVisible();
    const background = await alert.evaluate((el) => getComputedStyle(el).backgroundColor);
    const reloaded = page.waitForEvent('load');
    await alert.getByRole('button', { name: 'Reload' }).click();

    // Assert
    await reloaded;
    expect(background).toBe(warning);
    await expect(alert).toBeHidden();
  });

  test('AC-8 429: "Try again in 5 seconds." counts down and goes away', async ({
    page,
    account,
    faults,
  }) => {
    // Arrange
    await account.signIn(page);
    await openFilesPage(page);
    await faults.answer(
      CREATE,
      { status: 429, code: 'rate_limited', title: 'Slow down' },
      { 'Retry-After': '5' },
      1,
    );

    // Act
    await createFolderInUi(page, 'banner-429');

    // Assert
    await expect(page.getByText(/Try again in [45] seconds\./)).toBeVisible();
    await expect(page.getByText(/Try again in [1-3] seconds?\./)).toBeVisible({ timeout: 6000 });
    await expect(notice(page, 'Too many requests.')).toBeHidden({ timeout: 8000 });
  });

  test('AC-8 507: a danger alert with the quota numbers', async ({ page, account, faults }) => {
    // Arrange
    await account.signIn(page);
    await openFilesPage(page);
    await faults.answer(CREATE, { status: 507, code: 'quota_exceeded', title: 'Full' }, {}, 1);
    const danger = await tokenValue(page, '--danger-bg', 'background-color');

    // Act
    await createFolderInUi(page, 'banner-507');
    const alert = page.getByRole('alert').filter({ hasText: 'Storage quota reached.' });

    // Assert
    await expect(alert).toContainText(/You use .+ of .+\./);
    expect(await alert.evaluate((el) => getComputedStyle(el).backgroundColor)).toBe(danger);
  });

  test('AC-8 500: the reference r-abc in code type, copied by "Copy reference"', async ({
    page,
    account,
    faults,
    engine,
    context,
  }) => {
    // Arrange
    await account.signIn(page);
    await openFilesPage(page);
    if (engine === 'chromium')
      await context.grantPermissions(['clipboard-read', 'clipboard-write'], { origin });
    await faults.answer(
      CREATE,
      { status: 500, code: 'internal', title: 'Boom' },
      { 'X-Request-Id': 'r-abc' },
      1,
    );

    // Act
    await createFolderInUi(page, 'banner-500');
    const alert = page
      .getByRole('alert')
      .filter({ hasText: 'Something went wrong on the server.' });
    await expect(alert).toBeVisible();
    const code = await alert.locator('.font-code').textContent();
    await alert.getByRole('button', { name: 'Copy reference' }).click();

    // Assert
    expect(code?.trim()).toBe('r-abc');
    await expect(alert).toContainText('Copied');
    if (engine === 'chromium')
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('r-abc');
  });
});
