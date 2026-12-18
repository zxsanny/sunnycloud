import { statSync } from 'node:fs';
import type { Page } from '@playwright/test';
import {
  createFolderInUi,
  downloadFromViewer,
  entry,
  filesRegion,
  folderLoaded,
  openFilesPage,
  openRowMenu,
  uploadInUi,
} from './app';
import { expect, origin, type Account, type Downloads } from './fixtures';

export interface SessionRun {
  folder: string;
  file: string;
  shareUrl: string;
}

/**
 * The full web session of IT-16-9 (16 tests.md): sign-in by invite through the mock provider, browse (a new folder,
 * into it and back by the breadcrumb), upload a small file into it, download it with the browser's own download,
 * create a share link for it and open the public page in a second tab of the same context.
 */
export async function fullSession(
  page: Page,
  account: Account,
  downloads: Downloads,
): Promise<SessionRun> {
  await account.signIn(page);

  const folder = 'session-folder';
  const file = 'session-notes.bin';
  await openFilesPage(page);
  await createFolderInUi(page, folder);
  await entry(page, folder).dblclick();
  await expect(filesRegion(page).getByRole('navigation', { name: 'Breadcrumb' })).toContainText(
    folder,
  );
  await folderLoaded(page);
  const bytes = Buffer.from('notes of the web session\n'.repeat(2000));
  await uploadInUi(page, file, bytes);
  await expect(entry(page, file)).toBeVisible();

  const download = page.waitForEvent('download');
  // The viewer's Download is a plain download link, so the browser's own download event fires.
  await downloadFromViewer(page, file);
  const saved = await downloads.save(await download);
  expect(statSync(saved).size).toBe(bytes.length);

  await (await openRowMenu(page, file)).getByRole('menuitem', { name: 'Share…' }).click();
  const dialog = page.getByRole('dialog', { name: `Share ${file}` });
  await dialog.getByRole('button', { name: 'Create link' }).click();
  await expect(dialog.getByRole('heading', { name: 'Link created' })).toBeVisible();
  const shareUrl = (await dialog.locator('#share-url').textContent())?.trim() ?? '';
  expect(shareUrl).toMatch(new RegExp(`^${origin}/s/`));
  await dialog.getByRole('button', { name: 'Done' }).click();

  const publicPage = await page.context().newPage();
  await publicPage.goto(shareUrl);
  await expect(publicPage.getByText(file).first()).toBeVisible();
  await publicPage.close();

  await filesRegion(page)
    .getByRole('navigation', { name: 'Breadcrumb' })
    .getByRole('link')
    .first()
    .click();
  await expect(entry(page, folder)).toBeVisible();
  return { folder, file, shareUrl };
}
