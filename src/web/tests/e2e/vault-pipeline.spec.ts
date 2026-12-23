// AZ-3675: the vault (F17) from the browser through the real server and back. Only for the api image of v1.2:
// `E2E_API_VARIANT=vault E2E_PLAYWRIGHT_ARGS=vault-pipeline tests/run.sh --profile web`.
import { readFileSync, writeFileSync } from 'node:fs';
import { randomBytes } from 'node:crypto';
import type { Page } from '@playwright/test';
import { purgeAccount, waitPurged } from './harness/accounts';
import { serverListing } from './harness/app';
import { expect, origin, test } from './harness/fixtures';

test.skip(process.env.E2E_API_VARIANT !== 'vault', 'the vault comes with v1.2');

const MIB = 1024 * 1024;
const PASSPHRASE = 'tidal mosaic harbor cactus ripple';
const JPEG = Buffer.concat([Buffer.from('ffd8ffe000104a46494600', 'hex'), randomBytes(300_000)]);

interface VaultRow {
  id: string;
  root_node_id: string;
}

test.beforeEach(async ({ page }) => {
  // Every browser then saves by a download; the save dialog is covered by tests/ui/vault.ui.spec.ts.
  await page.addInitScript(() => {
    delete (window as { showSaveFilePicker?: unknown }).showSaveFilePicker;
  });
});

test.afterEach(async ({ logs }) => {
  expect(logs.csp, 'securitypolicyviolation events').toEqual([]);
});

const press = (page: Page, name: string) => page.getByRole('button', { name, exact: true }).click();
const inVault = (page: Page, name: string) => page.getByRole('row', { name, exact: true });

async function createVault(page: Page): Promise<void> {
  await page.goto('/vaults/new');
  await page.getByRole('tab', { name: 'My own' }).click();
  await page.getByLabel('Passphrase', { exact: true }).fill(PASSPHRASE);
  await page.getByLabel('Passphrase again').fill(PASSPHRASE);
  await press(page, 'Create the vault');
  await page.getByLabel('I have saved the recovery key').check();
  await press(page, 'Open the vault');
}

async function unlock(page: Page, passphrase: string): Promise<void> {
  await page.getByLabel('Passphrase', { exact: true }).fill(passphrase);
  await press(page, 'Open');
}

async function add(page: Page, name: string, content: Buffer): Promise<void> {
  // Through a file: Playwright takes no buffer above 50 MB.
  const path = test.info().outputPath(name);
  writeFileSync(path, content);
  await expect(page.getByRole('button', { name: 'Add files', exact: true })).toBeEnabled();
  await page.locator('[data-vault-picker]').setInputFiles(path);
}

async function vaultOf(page: Page): Promise<VaultRow> {
  const listed = await page.request.get('/api/v1/vaults');
  return ((await listed.json()) as { items: VaultRow[] }).items[0]!;
}

const stored = async (page: Page) => serverListing(page, (await vaultOf(page)).root_node_id);

test('AC-1, AC-2: a file comes back as it was, the server has ciphertext, no media job and no share', async ({
  page,
  account,
  downloads,
  harness,
}) => {
  // Arrange
  const content = randomBytes(10 * MIB);
  await account.signIn(page);
  await createVault(page);

  // Act
  await add(page, 'Medical records.zip', content);
  await expect(inVault(page, 'Medical records.zip')).toBeVisible();
  await add(page, 'Passport.jpg', JPEG);
  await expect(inVault(page, 'Passport.jpg')).toBeVisible();
  await press(page, 'Lock');
  await unlock(page, PASSPHRASE);
  const download = page.waitForEvent('download');
  await inVault(page, 'Medical records.zip').dblclick();
  const back = readFileSync(await downloads.save(await download));

  // Assert
  expect(back.equals(content)).toBe(true);
  const files = await stored(page);
  expect(files).toHaveLength(2);
  for (const file of files) {
    expect(file.name).not.toMatch(/medical|passport/i);
    expect(file.media_type).toBeNull();
    const served = await (await page.request.get(`/api/v1/nodes/${file.node_id}/content`)).body();
    expect(served.includes(content.subarray(0, 64)) || served.includes(JPEG.subarray(0, 64))).toBe(
      false,
    );
    const share = await page.request.post('/api/v1/shares', {
      data: { node_id: file.node_id },
      headers: { Origin: origin },
    });
    expect([share.status(), ((await share.json()) as { code: string }).code]).toEqual([
      422,
      'target_not_shareable',
    ]);
  }
  expect((await harness.ctl.call('db-probe', { query: 'vault_rows' })).jobs).toBe(0);
});

test('AC-3: exchanged files are refused, and so is a changed header in another browser', async ({
  page,
  account,
  browser,
  harness,
}) => {
  // Arrange
  await account.signIn(page);
  await createVault(page);
  for (const name of ['Will.odt', 'Passport.pdf']) {
    await add(page, name, randomBytes(100_000));
    await expect(inVault(page, name)).toBeVisible();
  }
  const [first, second] = await stored(page);
  const saved: string[] = [];
  page.on('download', (download) => saved.push(download.suggestedFilename()));

  // Act
  await harness.ctl.call('vault-swap', { first: first!.node_id, second: second!.node_id });
  await page.reload();
  await unlock(page, PASSPHRASE);
  for (const name of ['Will.odt', 'Passport.pdf']) {
    await inVault(page, name).dblclick();
    await expect(
      page.getByText('This file was changed or damaged on the server. Nothing was saved.'),
    ).toBeVisible();
    await press(page, `Dismiss the message about ${name}`);
  }

  // Assert
  expect(saved).toEqual([]);

  // Act: a browser that has not seen the vault before, and one changed byte in the copy it gets.
  const other = await browser.newContext({ storageState: await page.context().storageState() });
  const { id } = await vaultOf(page);
  await other.route(`**/api/v1/vaults/${id}`, async (route) => {
    const answer = await route.fetch();
    const vault = (await answer.json()) as { header: string };
    const header = Buffer.from(vault.header, 'base64');
    header[300]! ^= 1;
    await route.fulfill({
      response: answer,
      json: { ...vault, header: header.toString('base64') },
    });
  });
  const elsewhere = await other.newPage();
  await elsewhere.goto(`/vaults/${id}`);
  await unlock(elsewhere, PASSPHRASE);

  // Assert
  await expect(
    elsewhere.getByText('The vault could not be opened', { exact: false }),
  ).toBeVisible();
  await expect(elsewhere.getByRole('button', { name: 'Lock', exact: true })).toBeHidden();
  await other.close();
});

test('AC-4, AC-5: too large is refused, a stale change gets 412, a wrong passphrase is reported, a purge leaves nothing', async ({
  page,
  account,
  browser,
  harness,
}) => {
  // Arrange
  const probe = () => harness.ctl.call('db-probe', { query: 'vault_rows' });
  const id = await account.signIn(page);
  await createVault(page);

  // Act, Assert: the size.
  await add(page, 'Holiday.mov', Buffer.alloc(101 * MIB));
  await expect(
    page.getByText('It is 105.9 MB. A file in the vault can be up to 100 MB.', { exact: false }),
  ).toBeVisible();
  expect(await stored(page)).toEqual([]);

  // Act, Assert: another browser changes the passphrase while this one is about to.
  const second = await browser.newContext({ storageState: await page.context().storageState() });
  const other = await second.newPage();
  await other.goto(`/vaults/${(await vaultOf(page)).id}`);
  await unlock(other, PASSPHRASE);
  const change = async (tab: Page, to: string) => {
    await press(tab, 'Change the passphrase');
    await tab.getByRole('tab', { name: 'My own' }).click();
    await tab.getByLabel('New passphrase', { exact: true }).fill(to);
    await tab.getByLabel('New passphrase again').fill(to);
    const answer = tab.waitForResponse((response) => response.url().endsWith('/header'));
    await press(tab, 'Change');
    return (await answer).status();
  };
  expect(await change(other, 'velvet anchor puzzle meadow lantern')).toBe(200);
  expect(await change(page, 'copper willow stanza orbit thimble')).toBe(412);
  await expect(page.getByText('Changed on another device.')).toBeVisible();

  // Act, Assert: the report of a wrong passphrase.
  const before = (await probe()).failures;
  await press(other, 'Lock');
  await unlock(other, PASSPHRASE);
  await expect(other.getByText('This passphrase does not open the vault.')).toBeVisible();
  await expect.poll(async () => (await probe()).failures).toBe(before + 1);
  const details = await harness.ctl.call('db-probe', { query: 'audit_detail_keys' });
  expect(JSON.stringify(details)).not.toMatch(/passphrase|key|name/i);
  await second.close();

  // Act, Assert: the account goes, and its vault with it.
  const vaults = () => harness.ctl.call('db-probe', { query: 'vaults' });
  const vault = (await vaultOf(page)).id;
  expect(JSON.stringify(await vaults())).toContain(vault);
  await purgeAccount(harness.ctl, id);
  account.id = null;
  expect(await waitPurged(harness.ctl, [id])).toEqual([]);
  expect(JSON.stringify(await vaults())).not.toContain(vault);
});
