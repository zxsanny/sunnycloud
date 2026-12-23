// AZ-4762 in one real Chromium: the place of the menu, the browser's own menu key, and a zip that the real Worker
// writes through a real file handle, which Python's zipfile then reads. The API is the unit tests' fake servers.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { fileHashOf } from '../support/contentServer';
import { patternBytes } from '../support/files';
import type { Node } from '../support/treeServer';
import { FakeApi } from './fakeApi';

const MIB = 1024 * 1024;
const LIST = `
import json, sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
assert z.testzip() is None
print(json.dumps({i.filename: i.file_size for i in z.infolist()}))
`;

function addFile(api: FakeApi, parent: Node, name: string, size: number) {
  const bytes = patternBytes(size);
  const node = api.tree.add(parent, {
    name,
    kind: 'file',
    size,
    content_hash: fileHashOf(bytes),
  });
  api.content.files.set(node.current_revision as string, { name, bytes });
}

/** The zip in the page's private storage, read by a program that shares no code with the writer. */
async function savedZip(page: Page): Promise<Record<string, number>> {
  const text = await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory();
    const file = await (await root.getFileHandle('saved.zip')).getFile();
    const bytes = new Uint8Array(await file.arrayBuffer());
    let binary = '';
    for (let at = 0; at < bytes.length; at += 32_768)
      binary += String.fromCharCode(...bytes.subarray(at, at + 32_768));
    return btoa(binary);
  });
  const dir = mkdtempSync(join(tmpdir(), 'sc-ui-'));
  try {
    writeFileSync(join(dir, 'saved.zip'), Buffer.from(text, 'base64'));
    return JSON.parse(
      execFileSync('python3', ['-I', '-c', LIST, join(dir, 'saved.zip')]).toString(),
    ) as Record<string, number>;
  } finally {
    rmSync(dir, { recursive: true });
  }
}

test('a right click downloads the selected folder and file as one zip', async ({ page }) => {
  // Arrange
  const api = new FakeApi();
  const trips = api.tree.add(api.tree.root, { name: 'Trips', kind: 'folder' });
  addFile(api, trips, 'map.pdf', 5 * MIB);
  addFile(api, api.tree.root, 'notes.txt', 11);
  await api.attach(page.context());
  await page.addInitScript(() => {
    (window as unknown as Record<string, unknown>)['showSaveFilePicker'] = async () =>
      (await navigator.storage.getDirectory()).getFileHandle('saved.zip', { create: true });
  });
  await page.goto('/');
  await page.getByRole('row', { name: 'notes.txt' }).click();
  await page.getByRole('row', { name: 'Trips' }).click({ modifiers: ['Control'] });

  // Act
  await page.getByRole('row', { name: 'Trips' }).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Download 2 items' }).click();

  // Assert
  await expect(page.getByText('Downloaded and checked in the browser.')).toBeVisible();
  expect(await savedZip(page)).toEqual({
    'Trips/': 0,
    'Trips/map.pdf': 5 * MIB,
    'notes.txt': 11,
  });
});

test('the menu opens at the pointer, stays inside the window and answers the menu key', async ({
  page,
}) => {
  // Arrange
  const api = new FakeApi();
  addFile(api, api.tree.root, 'notes.txt', 11);
  await api.attach(page.context());
  await page.goto('/');
  const row = page.getByRole('row', { name: 'notes.txt' });
  const menu = page.getByRole('menu', { name: 'Actions for notes.txt' });
  const box = await row.boundingBox();
  if (!box) throw new Error('the row is not on the page');
  const middle = box.y + box.height / 2;

  // Act
  await page.mouse.click(box.x + 200, middle, { button: 'right' });
  const atPointer = await menu.boundingBox();
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  // Short, so that the menu has no room below the row.
  const resized = page.evaluate(
    () => new Promise<void>((done) => addEventListener('resize', () => done(), { once: true })),
  );
  await page.setViewportSize({ width: 1280, height: Math.ceil(middle) + 40 });
  await resized;
  await page.mouse.click(box.x + 200, middle, { button: 'right' });
  const nearEdge = await menu.boundingBox();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Shift+F10');

  // Assert
  await expect(menu).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Open' })).toBeFocused();
  expect(atPointer?.x).toBeCloseTo(box.x + 200, 0);
  expect(atPointer?.y).toBeCloseTo(middle, 0);
  expect((nearEdge?.y ?? 0) + (nearEdge?.height ?? 0)).toBeLessThanOrEqual(middle + 40);
});

test('the empty space below the list makes a new document in the folder', async ({ page }) => {
  // Arrange
  const api = new FakeApi();
  addFile(api, api.tree.root, 'notes.txt', 11);
  await api.attach(page.context());
  await page.goto('/');
  await expect(page.getByRole('row', { name: 'notes.txt' })).toBeVisible();

  // Act
  await page.mouse.click(800, 600, { button: 'right' });
  await page.getByRole('menuitem', { name: 'New Excel Document' }).click();
  await page.keyboard.type('Budget');
  await page.keyboard.press('Enter');

  // Assert
  await expect(page.getByRole('row', { name: 'Budget.xlsx' })).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(api.uploads.nodes.map((node) => node.name)).toEqual(['Budget.xlsx']);
  const sent = api.uploads.nodes[0]?.revision?.bytes ?? new Uint8Array();
  expect(Buffer.from(sent.slice(0, 4)).toString('latin1')).toBe('PK\u0003\u0004');
});
