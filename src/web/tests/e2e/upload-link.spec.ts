// AZ-4789: a link through which people without an account send files, against the real stack. The owner makes it in the
// folder's share dialog; the visitor is a second browser context that never signed in.
import { entry, openFilesPage, openRowMenu, seedFolder, serverListing } from './harness/app';
import { expect, test } from './harness/fixtures';

const MIB = 1024 * 1024;
const file = (name: string, size: number) => ({
  name,
  mimeType: 'application/octet-stream',
  buffer: Buffer.alloc(size, 7),
});

test('AZ-4789: a visitor sends a small and a large file into the folder, until the owner revokes the link', async ({
  page,
  account,
  browser,
}) => {
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);
  const folder = await seedFolder(page, 'Wedding');
  await openFilesPage(page);
  await (await openRowMenu(page, 'Wedding')).getByRole('menuitem', { name: 'Share…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Share Wedding' });
  await dialog.getByRole('button', { name: 'Create link' }).click();
  const url = (await dialog.locator('#share-url').textContent()) ?? '';
  const signedOut = await browser.newContext();
  const visitor = await signedOut.newPage();

  // Act
  await visitor.goto(url);
  await expect(visitor.getByRole('heading', { name: 'Send files to Wedding' })).toBeVisible();
  const picker = visitor.getByLabel('Files to send');
  await picker.setInputFiles([file('small.bin', 1000), file('large.bin', 5 * MIB + 1)]);
  await expect(visitor.getByText('2 of 2 received')).toBeVisible({ timeout: 60_000 });
  const listed = await serverListing(page, folder);
  await dialog.getByRole('button', { name: 'Done' }).click();
  await (await openRowMenu(page, 'Wedding')).getByRole('menuitem', { name: 'Share…' }).click();
  await expect(dialog.getByText('Received 2 files, 5.2 MB of 10.0 GB')).toBeVisible();
  await dialog.getByRole('button', { name: /^Revoke link created/ }).click();
  await dialog.getByRole('button', { name: 'Revoke link' }).click();
  await expect(dialog.getByText('This folder has no links yet.')).toBeVisible();
  await picker.setInputFiles([file('late.bin', 10)]);

  // Assert
  await expect(visitor.getByRole('heading', { name: "This link isn't available" })).toBeVisible();
  expect(listed.map((item) => item.name).sort()).toEqual(['large.bin', 'small.bin']);
  expect(visitor.url()).not.toContain('sc_shr_');
  await dialog.getByRole('button', { name: 'Close share dialog' }).click();
  await entry(page, 'Wedding').dblclick();
  await expect(entry(page, 'large.bin')).toBeVisible();
  await expect(entry(page, 'late.bin')).toHaveCount(0);
  await signedOut.close();
});
