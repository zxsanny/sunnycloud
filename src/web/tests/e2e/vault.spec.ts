// AZ-3948's browser leg (IT-16-19, FT-P-73 step 2) on the web harness (AZ-3950): the api image's bundle is a v1.0
// release build (made without WEB_VAULT_PAGE), so /vault shows the placeholder, no navigation item, menu entry
// or create control names the vault anywhere, and the browser fetches no vault file.
import type { Page } from '@playwright/test';
import { createFolderInUi, entry, openFilesPage, openRowMenu } from './harness/app';
import { expect, test } from './harness/fixtures';

const FOLDER = 'Holiday photos';

test.skip(process.env.E2E_API_VARIANT === 'vault', 'v1.2 has the vault: vault-pipeline.spec.ts');

test.afterEach(async ({ logs }) => {
  expect(logs.csp, 'securitypolicyviolation events').toEqual([]);
});

/** Every visible link, button, menu item, tab and field of the page whose name, text or target names the vault. */
async function vaultControls(page: Page, where: string): Promise<string[]> {
  const found = await page.evaluate(() => {
    const selector = 'a, button, input, select, [role="menuitem"], [role="tab"], [role="link"]';
    return [...document.querySelectorAll<HTMLElement>(selector)]
      .filter((element) => element.getClientRects().length > 0)
      .map((element) =>
        [
          element.textContent ?? '',
          element.getAttribute('aria-label') ?? '',
          element.getAttribute('title') ?? '',
          element.getAttribute('href') ?? '',
          element.getAttribute('placeholder') ?? '',
        ].join(' | '),
      )
      .filter((text) => /vault/i.test(text));
  });
  return found.map((text) => `${where}: ${text}`);
}

test('v1.0: /vault shows "not available in this version" and no vault surface exists (AC-1, AC-2)', async ({
  page,
  account,
  logs,
}) => {
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);
  await createFolderInUi(page, FOLDER);
  await expect(entry(page, FOLDER)).toBeVisible();
  const found: string[] = [];

  // Act
  await page.setViewportSize({ width: 1280, height: 900 });
  found.push(...(await vaultControls(page, 'files page')));
  await openRowMenu(page, FOLDER);
  found.push(...(await vaultControls(page, 'row menu')));
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: /^Account menu for / }).click();
  found.push(...(await vaultControls(page, 'account menu')));
  await page.keyboard.press('Escape');
  await page.goto('/account');
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  found.push(...(await vaultControls(page, 'account page')));
  await page.setViewportSize({ width: 375, height: 900 });
  await openFilesPage(page);
  await page.getByRole('button', { name: 'Open navigation' }).click();
  found.push(...(await vaultControls(page, 'navigation drawer')));
  await page.keyboard.press('Escape');
  await page.goto('/vaults');

  // Assert
  await expect(page.getByText('The vault is not available in this version.')).toBeVisible();
  expect(await page.locator('[data-vault-page]').count()).toBe(0);
  expect(found).toEqual([]);
  const vaultFetches = logs.net
    .filter((net) => net.request.resourceType() !== 'document')
    .map((net) => net.url.pathname)
    .filter((path) => /vault/i.test(path));
  expect(vaultFetches).toEqual([]);
});
