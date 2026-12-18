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

/**
 * An entry of the open folder's listing: its row in the list view, its tile in the grid view. A click selects it and a
 * double click opens it (AZ-4701).
 */
export function entry(page: Page, name: string): Locator {
  return filesRegion(page).getByRole('row', { name, exact: true });
}

/** Downloads a file by the Download link of the viewer, which a double click on its entry opens, and closes it. */
export async function downloadFromViewer(page: Page, name: string) {
  await entry(page, name).dblclick();
  await page.getByRole('dialog', { name }).getByRole('link', { name: 'Download' }).click();
  await page.keyboard.press('Escape');
}

/** Opens an entry's row menu (Download, Share…, Rename…, Move to…, Delete) and returns the menu. */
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

/** The live-channel status of the page once its socket is subscribed. */
export function liveStatus(page: Page): Locator {
  return page.getByRole('status', { name: 'Live updates: Live' });
}

/**
 * A folder made through the API with the page's own cookies (a seeded entry for a listing check), under `parentId`
 * or under the account's root; its node id.
 */
export async function seedFolder(page: Page, name: string, parentId?: string): Promise<string> {
  const parent = parentId ?? (await rootId(page));
  const made = await page.request.post('/api/v1/nodes', {
    data: { parent_id: parent, name },
    headers: { Origin: new URL(settings.baseUrl).origin },
  });
  expect(made.status(), `${name}: ${await made.text()}`).toBe(201);
  return ((await made.json()) as { node_id: string }).node_id;
}

/** A new folder under the root (`<prefix>-<now>`), opened, with the live channel subscribed; its node id. */
export async function openFreshFolder(page: Page, prefix: string): Promise<string> {
  await openFilesPage(page);
  const folder = await seedFolder(page, `${prefix}-${Date.now()}`);
  await openFilesPage(page, `/folders/${folder}`);
  await expect(liveStatus(page)).toBeVisible();
  return folder;
}

/** A row of a folder's listing as the server gives it (the fields the suites read). */
export interface ServerChild {
  node_id: string;
  name: string;
  kind: 'file' | 'folder';
  media_type: string | null;
}

/** The rows of a folder, read from the server (not from the page), every page of it, in the server's order. */
export async function serverListing(page: Page, folderId: string): Promise<ServerChild[]> {
  const rows: ServerChild[] = [];
  let after: string | null = null;
  do {
    const query: string = after === null ? '' : `?after=${encodeURIComponent(after)}`;
    const listed = await page.request.get(`/api/v1/nodes/${folderId}/children${query}`);
    expect(listed.status()).toBe(200);
    const body = (await listed.json()) as { items: ServerChild[]; next: string | null };
    rows.push(...body.items);
    after = body.next;
  } while (after !== null);
  return rows;
}

/** The names in a folder, read from the server (not from the page), every page of it. */
export async function serverChildren(page: Page, folderId: string): Promise<string[]> {
  return (await serverListing(page, folderId)).map((row) => row.name);
}

export async function rootId(page: Page): Promise<string> {
  const root = await page.request.get('/api/v1/nodes/root');
  expect(root.status()).toBe(200);
  return ((await root.json()) as { node_id: string }).node_id;
}
