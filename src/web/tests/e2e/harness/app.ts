import type { Locator, Page } from '@playwright/test';
import { expect } from '@playwright/test';
import { settings } from './env';

/**
 * The web app's own controls, by role and accessible name (the names the pages give them), so a suite reads like
 * the user's steps. A change of a label in the app is a change of the suite.
 */
export function filesRegion(page: Page): Locator {
  return page.getByRole('region', { name: 'Files' });
}

/** The name of an entry of the open folder's listing (list view: the name link of its row). */
export function entry(page: Page, name: string): Locator {
  return filesRegion(page).getByRole('link', { name, exact: true });
}

/** Opens an entry's row menu (Download, Share link…, Rename…, Move to…, Delete) and returns the menu. */
export async function openRowMenu(page: Page, name: string): Promise<Locator> {
  await filesRegion(page)
    .getByRole('button', { name: `Actions for ${name}`, exact: true })
    .click();
  return page.getByRole('menu', { name: `Actions for ${name}` });
}

/** A notice of the app-level notice area, by its bold title. */
export function notice(page: Page, title: string): Locator {
  return page.getByText(title, { exact: true });
}

export async function openFilesPage(page: Page, path = '/'): Promise<void> {
  await page.goto(path);
  await folderLoaded(page);
}

/** The open folder is loaded: its actions are enabled only then (an upload picked earlier is refused). */
export async function folderLoaded(page: Page): Promise<void> {
  await expect(filesRegion(page).getByRole('button', { name: 'New folder' })).toBeEnabled();
}

/** "New folder", a name, "Create": the folder appears in the listing. */
export async function createFolderInUi(page: Page, name: string): Promise<void> {
  await filesRegion(page).getByRole('button', { name: 'New folder' }).click();
  await page.getByLabel('Folder name').fill(name);
  await page.getByRole('button', { name: 'Create', exact: true }).click();
}

/** The file picker of "Upload files" given one file: the upload runs through the page's transfer engine. */
export async function uploadInUi(page: Page, name: string, bytes: Buffer): Promise<void> {
  await page
    .getByLabel('Choose files to upload')
    .setInputFiles({ name, mimeType: 'application/octet-stream', buffer: bytes });
}

/** A folder made through the API with the page's own cookies (a seeded entry for a listing check). */
export async function seedFolder(page: Page, name: string): Promise<string> {
  const root = await page.request.get('/api/v1/nodes/root');
  expect(root.status()).toBe(200);
  const { node_id: parentId } = (await root.json()) as { node_id: string };
  const made = await page.request.post('/api/v1/nodes', {
    data: { parent_id: parentId, name },
    headers: { Origin: new URL(settings.baseUrl).origin },
  });
  expect(made.status(), await made.text()).toBe(201);
  return ((await made.json()) as { node_id: string }).node_id;
}

/** The names in a folder, read from the server (not from the page). */
export async function serverChildren(page: Page, folderId: string): Promise<string[]> {
  const listed = await page.request.get(`/api/v1/nodes/${folderId}/children`);
  expect(listed.status()).toBe(200);
  const body = (await listed.json()) as { items: { name: string }[] };
  return body.items.map((item) => item.name);
}

export async function rootId(page: Page): Promise<string> {
  const root = await page.request.get('/api/v1/nodes/root');
  return ((await root.json()) as { node_id: string }).node_id;
}
