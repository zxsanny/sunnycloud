// AZ-4933 and AZ-4934 in one real Chromium under the site's own CSP (deploy/compose/csp.txt): the Worker, the zip
// library and the browser's private files are real; the API is the fake of the unit tests.
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { AES_7ZIP, PASSWORD } from '../../src/lib/transfer/archive/fixtures/protected';
import { fileHashOf } from '../support/contentServer';
import { FakeApi } from './fakeApi';

const CSP = readFileSync('../../deploy/compose/csp.txt', 'utf8').trim();

async function start(page: Page, api: FakeApi) {
  const problems: string[] = [];
  page.on('console', (message) => {
    if (/Content Security Policy/i.test(message.text())) problems.push(message.text());
  });
  page.on('pageerror', (error) => problems.push(String(error)));
  await api.attach(page.context());
  await page.route('**/*', async (route) => {
    if (route.request().resourceType() !== 'document') return route.fallback();
    const answer = await route.fetch();
    await route.fulfill({
      response: answer,
      headers: { ...answer.headers(), 'content-security-policy': CSP },
    });
  });
  await page.goto('/');
  return problems;
}

function store(api: FakeApi, name: string, bytes: Uint8Array) {
  const node = api.tree.add(api.tree.root, {
    name,
    kind: 'file',
    size: bytes.length,
    content_hash: fileHashOf(bytes),
  });
  api.content.files.set(node.current_revision as string, { name, bytes });
  return node;
}

/** The private files that zips leave behind in the browser. */
const leftBehind = (page: Page) =>
  page.evaluate(async () => {
    const root = (await navigator.storage.getDirectory()) as unknown as {
      keys(): AsyncIterable<string>;
    };
    const names: string[] = [];
    for await (const name of root.keys()) if (name.startsWith('zip-')) names.push(name);
    return names;
  });

const contentOf = (api: FakeApi, name: string) => {
  const made = api.uploads.nodes.find((node) => node.name === name);
  return made?.revision && Buffer.from(made.revision.bytes);
};

test('opens a protected zip and takes one file out of it', async ({ page }) => {
  // Arrange
  const api = new FakeApi();
  store(api, 'aes.zip', Buffer.from(AES_7ZIP, 'base64'));
  const problems = await start(page, api);

  // Act
  await page.getByRole('row', { name: 'aes.zip' }).dblclick();
  const dialog = page.getByRole('dialog', { name: 'aes.zip' });
  await dialog.getByRole('button', { name: 'docs' }).click();
  await dialog.getByRole('checkbox', { name: 'Select a.txt' }).check();
  await dialog.getByLabel('Password of the zip').fill('not this one');
  await dialog.getByRole('button', { name: 'Extract 1 item' }).click();
  await expect(dialog.getByText('This password does not open the zip.')).toBeVisible();
  await page.screenshot({ path: `${process.env.UI_SHOTS ?? test.info().outputDir}/zip-open.png` });
  await dialog.getByLabel('Password of the zip').fill(PASSWORD);
  await dialog.getByRole('button', { name: 'Extract 1 item' }).click();

  // Assert
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole('row', { name: 'a.txt' })).toBeVisible();
  expect(contentOf(api, 'a.txt')?.toString()).toBe('hello from the zip\n');
  await expect.poll(() => leftBehind(page)).toEqual([]);
  expect(problems).toEqual([]);
});

test('makes a protected zip from the menu, which opens with its password', async ({ page }) => {
  // Arrange
  const api = new FakeApi();
  store(api, 'plan.txt', Buffer.from('the plan'));
  const problems = await start(page, api);

  // Act
  await page.getByRole('row', { name: 'plan.txt' }).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Zip…' }).click();
  const dialog = page.getByRole('dialog', { name: 'New zip' });
  await dialog.getByRole('checkbox', { name: 'Protect with a password' }).check();
  await dialog.getByLabel('Password', { exact: true }).fill('four random words');
  await dialog.getByLabel('Password again').fill('four random words');
  await page.screenshot({ path: `${process.env.UI_SHOTS ?? test.info().outputDir}/zip-make.png` });
  await dialog.getByRole('button', { name: 'Create zip' }).click();
  await expect(dialog).toHaveCount(0);
  await page.getByRole('row', { name: 'plan.zip' }).dblclick();
  const opened = page.getByRole('dialog', { name: 'plan.zip' });
  await opened.getByLabel('Password of the zip').fill('four random words');
  await opened.getByRole('button', { name: 'Extract all' }).click();

  // Assert
  await expect(opened).toHaveCount(0);
  await expect.poll(() => contentOf(api, 'plan.txt')?.toString()).toBe('the plan');
  expect(contentOf(api, 'plan.zip')?.includes('the plan')).toBe(false);
  await expect.poll(() => leftBehind(page)).toEqual([]);
  expect(problems).toEqual([]);
});
