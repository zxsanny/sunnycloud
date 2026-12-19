// The vault page in one real Chromium (AZ-3954): its Worker, the WASM of the vault core and the release
// Content-Security-Policy are real, the API is the fake of tests/ui/fakeApi.ts. The rules of the page are proved by
// src/lib/vault/vault.test.ts; this is the one path that needs a browser.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { patternBytes } from '../support/files';
import { FakeApi } from './fakeApi';

test.use({ baseURL: 'http://localhost:4174' });

const CSP = readFileSync('../../deploy/compose/csp.txt', 'utf8').trim();

/** The app as the release serves it, and a save dialog that answers with a private browser file. */
async function open(page: Page, api: FakeApi) {
  const context = page.context();
  await context.route('http://localhost:4174/**', async (route) => {
    const answer = await route.fetch();
    await route.fulfill({
      response: answer,
      headers: { ...answer.headers(), 'content-security-policy': CSP },
    });
  });
  await api.attach(context);
  await page.addInitScript(() => {
    const seen: string[] = [];
    Object.assign(window, {
      refusedByPolicy: seen,
      showSaveFilePicker: async () =>
        (await navigator.storage.getDirectory()).getFileHandle('saved', { create: true }),
    });
    addEventListener('securitypolicyviolation', (event) => seen.push(event.blockedURI));
  });
  await page.goto('/vault');
}

/** Takes the six suggested words and types them on the check step, as a person does. */
async function chooseWords(page: Page): Promise<string> {
  await expect(page.locator('[data-words]')).toHaveText(/\w/);
  const words = (await page.locator('[data-words]').textContent())?.trim() ?? '';
  expect(words.split(/\s+/)).toHaveLength(6);
  await page.getByRole('button', { name: 'Next' }).click();
  await page.getByLabel('The six words').pressSequentially(words.toUpperCase());
  return words;
}

/** A checksum, not the bytes: a million numbers take the test tool many seconds on a busy machine. */
const savedHash = (page: Page) =>
  page.evaluate(async () => {
    const root = await navigator.storage.getDirectory();
    const file = await (await root.getFileHandle('saved', { create: true })).getFile();
    const hash = await crypto.subtle.digest('SHA-256', await file.arrayBuffer());
    return [...new Uint8Array(hash)].map((byte) => byte.toString(16).padStart(2, '0')).join('');
  });

/** Everything the page still holds as text after a garbage collection. */
async function heap(page: Page): Promise<string> {
  const session = await page.context().newCDPSession(page);
  const parts: string[] = [];
  session.on('HeapProfiler.addHeapSnapshotChunk', ({ chunk }) => parts.push(chunk));
  await session.send('HeapProfiler.takeHeapSnapshot', { reportProgress: false });
  return parts.join('');
}

test('a vault is made, used, locked and opened again, and nothing readable is left outside it', async ({
  page,
}) => {
  // Arrange
  const api = new FakeApi();
  const requested: string[] = [];
  page.on('request', (request) => requested.push(request.url()));
  const content = patternBytes(1_200_000);
  await open(page, api);

  // Act: make the vault, put a file and a folder into it, get the file back.
  await page.getByRole('button', { name: 'Create a vault' }).click();
  const passphrase = await chooseWords(page);
  await page.getByRole('button', { name: 'Create the vault' }).click();
  const recoveryKey = (await page.locator('[data-recovery-key]').textContent()) ?? '';
  await page.getByLabel('I have saved the recovery key').check();
  await page.getByRole('button', { name: 'Open the vault' }).click();
  await expect(page.getByRole('button', { name: 'Add files' })).toBeEnabled();
  await page.locator('[data-vault-picker]').setInputFiles({
    name: 'Salary.pdf',
    mimeType: 'application/pdf',
    buffer: Buffer.from(content),
  });
  await page.getByRole('button', { name: 'Salary.pdf', exact: true }).click();

  // Assert
  const hash = createHash('sha256').update(content).digest('hex');
  await expect.poll(() => savedHash(page)).toBe(hash);
  const inVault = api.tree.childrenOf(api.vault?.root ?? '');
  expect(inVault.map((node) => node.name.length)).toEqual([216]);
  const stored = api.content.files.get(inVault[0]?.current_revision ?? '');
  expect(Buffer.from(stored?.bytes ?? []).includes(Buffer.from(content.slice(0, 64)))).toBe(false);

  // Act: lock.
  const openWorkers = page.workers().length;
  await page.getByRole('button', { name: 'Lock', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'The vault is locked' })).toBeVisible();

  // Assert
  expect(page.workers()).toHaveLength(openWorkers - 1);
  const storage = await page.evaluate(async () => {
    const databases = (await indexedDB.databases()).map(({ name }) => name);
    const kept = { ...localStorage, ...sessionStorage, cookie: document.cookie };
    return JSON.stringify({ databases, caches: await caches.keys(), kept });
  });
  expect(storage).not.toContain('Salary');
  // Not the file name: the test tool's own recording of the page keeps that.
  const left = storage + (await heap(page));
  for (const secret of [passphrase, recoveryKey]) expect(left.includes(secret)).toBe(false);

  // Act: a wrong passphrase, then the right one.
  const typed = page.getByLabel('Passphrase', { exact: true });
  await typed.fill('not the passphrase at all');
  await page.getByRole('button', { name: 'Open', exact: true }).click();
  await expect(page.getByText('This passphrase does not open the vault.')).toBeVisible();
  await typed.fill(passphrase);
  await page.getByRole('button', { name: 'Open', exact: true }).click();

  // Assert
  await expect(page.getByRole('button', { name: 'Salary.pdf', exact: true })).toBeVisible();
  expect(api.vault?.failures).toBe(1);
  expect(requested.filter((url) => new URL(url).hostname !== 'localhost')).toEqual([]);
  const refused = await page.evaluate(
    () => (window as unknown as { refusedByPolicy: string[] }).refusedByPolicy,
  );
  expect(refused).toEqual([]);
});

/** Keeps the answers to these addresses back until the returned function is called. */
async function hold(page: Page, url: string) {
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  await page.context().route(url, async (route) => {
    await held;
    await route.fallback();
  });
  return release;
}

test('a slow start moves nothing under a click and loses no file without a word', async ({
  page,
}) => {
  // Arrange: the form is open, the vault core is still on its way.
  await open(page, new FakeApi());
  const loadCore = await hold(page, '**/vault_core_bg*');
  await page.getByRole('button', { name: 'Create a vault' }).click();
  const create = page.getByRole('button', { name: 'Next' });
  // From the heading: the test tool may scroll the page.
  const below = async () => {
    const heading = page.getByRole('heading', { name: 'Choose a passphrase' });
    return (await create.boundingBox())!.y - (await heading.boundingBox())!.y;
  };
  const before = await below();

  // Act
  loadCore();
  await expect(page.locator('[data-words]')).toHaveText(/\w/);

  // Assert
  expect(await below()).toBeCloseTo(before, 0);

  // Arrange: the vault is open, the answer about its folder is still on its way.
  await chooseWords(page);
  await page.getByRole('button', { name: 'Create the vault' }).click();
  await page.getByLabel('I have saved the recovery key').check();
  const answer = await hold(page, '**/api/v1/nodes/**');
  await page.getByRole('button', { name: 'Open the vault' }).click();
  await expect(page.getByRole('button', { name: 'Add files' })).toBeDisabled();

  // Act
  await page.locator('[data-vault-picker]').setInputFiles({
    name: 'Salary.pdf',
    mimeType: 'application/pdf',
    buffer: Buffer.from('early'),
  });

  // Assert
  await expect(page.getByText('Salary.pdf was not added.')).toBeVisible();
  answer();
  await expect(page.getByRole('button', { name: 'Add files' })).toBeEnabled();
});
