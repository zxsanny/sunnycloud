// The vault page in one real Chromium (AZ-3954): its Worker, the WASM of the vault core and the release
// Content-Security-Policy are real, the API is the fake of tests/ui/fakeApi.ts. The rules of the page are proved by
// src/lib/vault/vault.test.ts; this is the one path that needs a browser.
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { patternBytes } from '../support/files';
import { makeNode } from '../support/treeServer';
import { FakeApi } from './fakeApi';

test.use({ baseURL: 'http://localhost:4174' });

const CSP = readFileSync('../../deploy/compose/csp.txt', 'utf8').trim();

/** The app as the release serves it, and a save dialog that answers with a private browser file. */
async function open(page: Page, api: FakeApi, path = '/vaults') {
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
  await page.goto(path);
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
  await page.getByRole('button', { name: 'New vault' }).click();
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
  await page.getByRole('row', { name: 'Salary.pdf', exact: true }).dblclick();

  // Assert
  const hash = createHash('sha256').update(content).digest('hex');
  await expect.poll(() => savedHash(page)).toBe(hash);
  const inVault = api.tree.childrenOf(api.vaults[0]?.root ?? '');
  expect(inVault.map((node) => node.name.length)).toEqual([1444]);
  const stored = api.content.files.get(inVault[0]?.current_revision ?? '');
  expect(Buffer.from(stored?.bytes ?? []).includes(Buffer.from(content.slice(0, 64)))).toBe(false);

  // Act: lock.
  const openWorkers = page.workers().length;
  await page.getByRole('button', { name: 'Lock', exact: true }).click();
  await expect(page.getByRole('heading', { name: '“Vault” is locked' })).toBeVisible();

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
  await expect(page.getByRole('row', { name: 'Salary.pdf', exact: true })).toBeVisible();
  expect(api.vaults[0]?.failures).toBe(1);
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
  await page.getByRole('button', { name: 'New vault' }).click();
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

/** Makes a vault with a passphrase of the person's own, through the form. */
async function makeVault(page: Page, passphrase: string, name?: string) {
  await page.getByRole('button', { name: 'New vault' }).click();
  await page.getByText('My own').click();
  if (name !== undefined) await page.getByLabel('Name of the vault').fill(name);
  await page.getByLabel('Passphrase', { exact: true }).fill(passphrase);
  await page.getByLabel('Passphrase again').fill(passphrase);
  await page.getByRole('button', { name: 'Create the vault' }).click();
  await page.getByLabel('I have saved the recovery key').check();
  await page.getByRole('button', { name: 'Open the vault' }).click();
  await expect(page.getByRole('button', { name: 'Add files' })).toBeEnabled();
}

test('several vaults are listed, each opens at its own address, and leaving one locks it (AZ-4754)', async ({
  page,
}) => {
  // Arrange
  const api = new FakeApi();
  const theirs = makeNode({ name: 'Trip papers', kind: 'folder', vault: true });
  api.tree.share(theirs, 'viewer', 'Olena');
  await open(page, api);
  const path = () => new URL(page.url()).pathname;
  const rows = page.getByRole('list', { name: 'Your vaults' }).getByRole('listitem');

  // Act: two vaults, each from the list.
  await makeVault(page, 'correct horse battery staple wagon');
  const first = path();
  await page.getByRole('link', { name: 'Vaults', exact: true }).last().click();
  await expect(rows).toHaveCount(1);
  await makeVault(page, 'another horse battery staple wagon', 'Family');
  const second = path();
  await page.getByRole('link', { name: 'Vaults', exact: true }).last().click();

  // Assert
  expect([first, second]).toEqual(['/vaults/vault-1', '/vaults/vault-2']);
  await expect(rows).toHaveCount(2);
  expect(path()).toBe('/vaults');
  await expect(
    page.getByRole('list', { name: 'Shared with you' }).getByRole('link', { name: 'Trip papers' }),
  ).toBeVisible();

  // Act: the first vault again, which was locked when the person left it.
  await rows.getByRole('link', { name: 'Vault', exact: true }).click();

  // Assert
  await expect(page.getByRole('heading', { name: '“Vault” is locked' })).toBeVisible();
  expect(path()).toBe(first);

  // Act: the address of the vault's folder leads to the vault's own address, and the old one to the list.
  await page.goto(`/vaults/${api.vaults[1]?.root}`);
  await expect(page.getByRole('heading', { name: '“Family” is locked' })).toBeVisible();
  const byFolder = path();
  await page.goto('/vault');
  await expect(rows).toHaveCount(2);

  // Assert
  expect(byFolder).toBe(second);
  expect(path()).toBe('/vaults');

  // Act: share from the list.
  await page.getByRole('button', { name: 'Share Family' }).click();

  // Assert
  await expect(page.getByRole('dialog', { name: 'Share Family' })).toContainText(
    'open it with its passphrase, which you tell them',
  );
});

test('the whole vault is saved as one zip, and a panel at the bottom right shows each step (AZ-4759)', async ({
  page,
}, info) => {
  // Arrange
  const api = new FakeApi();
  await open(page, api);
  await makeVault(page, 'correct horse battery staple wagon', 'Family');
  await expect(page.getByRole('button', { name: 'Download all' })).toBeDisabled();
  const video = patternBytes(1_500_000);
  const files = [
    { name: 'video.mov', mimeType: 'video/quicktime', buffer: Buffer.from(video) },
    { name: 'Notes.txt', mimeType: 'text/plain', buffer: Buffer.from('one') },
  ];
  await page.locator('[data-vault-picker]').setInputFiles(files);
  for (const { name } of files)
    await expect(page.getByRole('row', { name, exact: true })).toBeVisible();
  const panel = page.getByRole('complementary', { name: /Transfers/ });
  await panel.getByRole('button', { name: 'Dismiss 2 files' }).click();
  await expect(panel).toHaveCount(0);
  const release = await hold(page, '**/api/v1/revisions/*/content*');
  const bar = (name: string) => panel.getByRole('progressbar', { name });
  const look = async (step: string) => {
    for (const [size, width, height] of [
      ['desktop', 1280, 800],
      ['phone', 390, 844],
    ] as const)
      for (const colorScheme of ['light', 'dark'] as const) {
        await page.setViewportSize({ width, height });
        await page.emulateMedia({ colorScheme });
        const path = info.outputPath(`${step}-${size}-${colorScheme}.png`);
        await page.screenshot({ path, animations: 'disabled' });
      }
    await page.setViewportSize({ width: 1280, height: 800 });
  };

  // Act
  await page.getByRole('button', { name: 'Download all' }).click();

  // Assert: at the bottom right, a bar for each step.
  await expect(bar('Downloading Family.zip')).toBeVisible();
  await expect(bar('Zipping Family.zip')).toHaveAttribute('aria-valuenow', '0');
  await expect(page.getByRole('button', { name: 'Download all' })).toBeDisabled();
  const box = (await panel.boundingBox())!;
  const { width, height } = page.viewportSize()!;
  expect(width - box.x - box.width).toBeLessThan(40);
  expect(height - box.y - box.height).toBeLessThan(40);
  await look('running');

  // Act
  release();
  await expect(panel.getByRole('status')).toHaveText('Saved · 2 files');

  // Assert: another program reads the zip.
  await look('saved');
  const bytes = await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory();
    const file = await (await root.getFileHandle('saved')).getFile();
    const url = await new Promise<string>((resolve) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result as string);
      reader.readAsDataURL(file);
    });
    return url.slice(url.indexOf(',') + 1);
  });
  const zip = info.outputPath('saved.zip');
  writeFileSync(zip, Buffer.from(bytes, 'base64'));
  const hash = createHash('sha256').update(video).digest('hex');
  const script =
    'import hashlib,sys,zipfile; z=zipfile.ZipFile(sys.argv[1]); print(z.testzip(), sorted(z.namelist()), hashlib.sha256(z.read("video.mov")).hexdigest())';
  const said = execFileSync('python3', ['-I', '-c', script, zip]).toString().trim();
  expect(said).toBe(`None ['Notes.txt', 'video.mov'] ${hash}`);
});

test('the open vault selects and opens like the files page (AZ-4761)', async ({ page }, info) => {
  // Arrange: files a to d and a folder.
  const api = new FakeApi();
  await open(page, api);
  await makeVault(page, 'correct horse battery staple wagon');
  await page.locator('[data-vault-picker]').setInputFiles(
    ['a.txt', 'b.txt', 'c.txt', 'd.txt'].map((name) => ({
      name,
      mimeType: 'text/plain',
      buffer: Buffer.from(`text of ${name}`),
    })),
  );
  await page.getByRole('button', { name: 'New folder' }).click();
  await page.getByRole('dialog').getByRole('textbox').fill('Papers');
  await page.getByRole('button', { name: 'Create', exact: true }).click();
  const row = (name: string) => page.getByRole('row', { name, exact: true });
  for (const name of ['a.txt', 'b.txt', 'c.txt', 'd.txt', 'Papers'])
    await expect(row(name)).toBeVisible();
  const selected = () =>
    page
      .locator('[data-entry][aria-selected="true"]')
      .evaluateAll((rows) => rows.map((item) => item.getAttribute('aria-label')));
  const path = () => new URL(page.url()).pathname;
  const top = path();
  let reads = 0;
  page.on('request', (request) => (reads += Number(request.url().includes('/api/v1/revisions'))));

  // Act
  await row('a.txt').click();
  const one = await selected();
  await row('c.txt').click({ modifiers: ['Control'] });
  const two = await selected();
  await row('a.txt').click();
  await row('d.txt').click({ modifiers: ['Shift'] });
  const range = await selected();
  await page.screenshot({ path: info.outputPath('selected.png') });
  await row('Papers').click();

  // Assert: a click opens nothing.
  expect(one).toEqual(['a.txt']);
  expect(two).toEqual(['a.txt', 'c.txt']);
  expect(range).toEqual(['a.txt', 'b.txt', 'c.txt', 'd.txt']);
  expect(path()).toBe(top);
  expect(reads).toBe(0);
  expect(await savedHash(page)).toBe(createHash('sha256').update('').digest('hex'));

  // Act: two files go into the folder, which a double click opens.
  await row('a.txt').click();
  await row('b.txt').click({ modifiers: ['Control'] });
  await page.getByRole('button', { name: 'Move to…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Move 2 items' });
  await dialog.getByRole('button', { name: 'Papers' }).click();
  await dialog.getByRole('button', { name: 'Move here' }).click();
  await expect(row('a.txt')).toHaveCount(0);
  await row('c.txt').click();
  await row('Papers').dblclick();

  // Assert: the other folder starts with nothing selected.
  await expect(row('b.txt')).toBeVisible();
  expect(path()).toMatch(new RegExp(`^${top}/.+`));
  await expect(row('c.txt')).toHaveCount(0);
  expect(await selected()).toEqual([]);

  // Act: a double click saves a file.
  await row('b.txt').dblclick();

  // Assert
  const hash = createHash('sha256').update('text of b.txt').digest('hex');
  await expect.poll(() => savedHash(page)).toBe(hash);

  // Act: both are deleted, after the ordinary question.
  await row('a.txt').click();
  await row('b.txt').click({ modifiers: ['Shift'] });
  const bar = page.getByRole('toolbar', { name: 'Selected items' });
  await bar.getByRole('button', { name: 'Delete' }).click();
  await expect(bar).toContainText('Delete 2 items?');
  await bar.getByRole('button', { name: 'Delete' }).click();

  // Assert
  await expect(page.getByText('Nothing here yet')).toBeVisible();
});

test('the list stays on the screen and the panel keeps its height while files are added (AZ-4778)', async ({
  page,
}, info) => {
  // Arrange: a folder with a file, and a watch on everything that comes and goes.
  await open(page, new FakeApi());
  await makeVault(page, 'correct horse battery staple wagon');
  const picker = page.locator('[data-vault-picker]');
  const text = (name: string) => ({
    name,
    mimeType: 'text/plain',
    buffer: Buffer.from(`text of ${name}`),
  });
  await picker.setInputFiles(text('first.txt'));
  await expect(page.getByRole('row', { name: 'first.txt', exact: true })).toBeVisible();
  const panel = page.getByRole('complementary', { name: /Transfers/ });
  await panel.getByRole('button', { name: 'Dismiss first.txt' }).click();
  await page.evaluate(() => {
    const seen = { withoutList: 0, heights: [] as number[] };
    Object.assign(window, { seen });
    new MutationObserver(() => {
      if (document.querySelector('[data-entry]') === null) seen.withoutList += 1;
      const height = document.querySelector('aside[aria-labelledby="vault-jobs-h"]')?.clientHeight;
      if (height !== undefined && !seen.heights.includes(height)) seen.heights.push(height);
    }).observe(document.body, { childList: true, subtree: true, attributes: true });
  });
  const names = Array.from({ length: 25 }, (_, at) => `scan ${String(at).padStart(2, '0')}.txt`);

  // Act
  await picker.setInputFiles(names.map(text));
  await expect(panel).toContainText('Added to the vault');

  // Assert
  await expect(page.locator('[data-entry]')).toHaveCount(26);
  const seen = await page.evaluate(
    () => (window as unknown as { seen: { withoutList: number; heights: number[] } }).seen,
  );
  expect(seen.withoutList).toBe(0);
  expect(seen.heights).toHaveLength(1);
  await page.screenshot({ path: info.outputPath('added.png') });
});
