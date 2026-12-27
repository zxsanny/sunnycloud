// Excel and Word files of a vault in one real Chromium under the release Content-Security-Policy (AZ-4937): they open in
// the editors, are saved encrypted, and open again with the edit. No request holds what is in them, or their name.
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { emptyDocx, pictureDocx } from '../support/wordRoom';
import { emptyXlsx } from '../support/xlsx';
import { FakeApi } from './fakeApi';

test.use({ baseURL: 'http://localhost:4174' });

const CSP = readFileSync('../../deploy/compose/csp.txt', 'utf8').trim();
const SECRET = 'salary of Olena';

/** An open vault with these files, and everything that left the page or broke its rules. */
async function openVault(page: Page, files: { name: string; buffer: Buffer }[]) {
  const api = new FakeApi();
  const sent: Buffer[] = [];
  const problems: string[] = [];
  page.on('request', (request) => {
    sent.push(Buffer.from(request.url()), request.postDataBuffer() ?? Buffer.alloc(0));
    if (!/^(blob:|data:|https?:\/\/localhost)/.test(request.url())) problems.push(request.url());
  });
  page.on('websocket', (socket) => {
    if (/\/live$/.test(new URL(socket.url()).pathname)) problems.push(socket.url());
  });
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
  await page.goto('/vaults');
  await page.getByRole('button', { name: 'New vault' }).click();
  await page.getByText('My own').click();
  const passphrase = 'correct horse battery staple wagon';
  await page.getByLabel('Passphrase', { exact: true }).fill(passphrase);
  await page.getByLabel('Passphrase again').fill(passphrase);
  await page.getByRole('button', { name: 'Create the vault' }).click();
  await page.getByLabel('I have saved the recovery key').check();
  await page.getByRole('button', { name: 'Open the vault' }).click();
  await expect(page.getByRole('button', { name: 'Add files' })).toBeEnabled();
  await page
    .locator('[data-vault-picker]')
    .setInputFiles(files.map((file) => ({ ...file, mimeType: 'application/octet-stream' })));
  const row = (name: string) => page.getByRole('row', { name, exact: true });
  for (const { name } of files) await expect(row(name)).toBeVisible();
  return { api, sent, problems, row };
}

const holds = (sent: Buffer[], text: string) =>
  sent.some((body) => body.includes(text) || body.includes(encodeURIComponent(text)));

test('a workbook of a vault is edited, saved encrypted and opened again', async ({
  page,
}, info) => {
  // Arrange
  const name = 'Budget.xlsx';
  const { sent, problems, row } = await openVault(page, [{ name, buffer: emptyXlsx() }]);
  const dialog = page.getByRole('dialog', { name });
  const cell = dialog.getByLabel('What is in the cell');

  // Act
  await row(name).dblclick();
  await expect(cell).toBeEnabled();
  await page.keyboard.type(SECRET);
  await page.keyboard.press('Enter');
  await page.keyboard.press('Control+s');
  await expect(dialog.getByText('All changes are saved.')).toBeVisible();
  await page.screenshot({ path: info.outputPath('sheet.png') });
  await dialog.getByRole('button', { name: 'Close' }).click();
  await expect(dialog).toHaveCount(0);
  await row(name).dblclick();
  await expect(cell).toBeEnabled();

  // Assert
  await expect(cell).toHaveValue(SECRET);
  expect(holds(sent, SECRET) || holds(sent, 'Budget')).toBe(false);
  expect(problems).toEqual([]);
});

test('a Word document of a vault is stored when it is closed right after typing', async ({
  page,
}, info) => {
  // Arrange
  const name = 'Contract.docx';
  const { api, sent, problems, row } = await openVault(page, [{ name, buffer: emptyDocx() }]);
  const dialog = page.getByRole('dialog', { name });
  const box = dialog.getByRole('textbox', { name: `Text of ${name}` });
  const before = api.content.files.size;

  // Act
  await row(name).dblclick();
  await expect(box).toBeFocused();
  await page.keyboard.type(SECRET);
  await page.screenshot({ path: info.outputPath('word.png') });
  await dialog.getByRole('button', { name: 'Close' }).click();
  await expect(dialog).toHaveCount(0);

  // Assert
  expect(api.content.files.size).toBe(before + 1);
  await row(name).dblclick();
  await expect(box).toHaveValue(new RegExp(SECRET));
  expect(holds(sent, SECRET) || holds(sent, 'Contract')).toBe(false);
  expect(problems).toEqual([]);
});

test('a Word document with a picture in a vault is edited, saved and opened again', async ({
  page,
}, info) => {
  // Arrange
  const name = 'Order.docx';
  const { sent, problems, row } = await openVault(page, [{ name, buffer: pictureDocx() }]);
  const dialog = page.getByRole('dialog', { name });
  const box = dialog.getByRole('textbox', { name: `Text of ${name}` });

  // Act
  await row(name).dblclick();
  await expect(box).toBeFocused();
  await page.keyboard.type(SECRET);
  await page.keyboard.press('Control+s');
  await expect(dialog.getByText('All changes are saved.')).toBeVisible();
  await page.screenshot({ path: info.outputPath('picture.png') });
  await dialog.getByRole('button', { name: 'Close' }).click();
  await expect(dialog).toHaveCount(0);
  await row(name).dblclick();

  // Assert
  await expect(box).toHaveValue(new RegExp(SECRET));
  expect(holds(sent, SECRET) || holds(sent, 'Order')).toBe(false);
  expect(problems).toEqual([]);
});

test('closing asks when the changes cannot be stored, and they stay on the screen', async ({
  page,
}, info) => {
  // Arrange
  const name = 'Budget.xlsx';
  const { row } = await openVault(page, [{ name, buffer: emptyXlsx() }]);
  const dialog = page.getByRole('dialog', { name });
  const cell = dialog.getByLabel('What is in the cell');
  await row(name).dblclick();
  await expect(cell).toBeEnabled();
  const full = { status: 507, json: { code: 'free_space_floor' } };
  await page.context().route('**/api/v1/staged-uploads/*', (route) => route.fulfill(full));

  // Act
  await page.keyboard.type(SECRET);
  await page.keyboard.press('Enter');
  await dialog.getByRole('button', { name: 'Close' }).click();

  // Assert
  await expect(dialog.getByText('Your last changes are not saved yet.')).toBeVisible();
  await expect(dialog.getByText(/Your changes are only on this page/)).toBeVisible();
  await page.screenshot({ path: info.outputPath('asks.png') });
  await dialog.getByRole('button', { name: 'Keep editing' }).click();
  await dialog.getByRole('textbox', { name: /^A2/ }).press('ArrowUp');
  await expect(cell).toHaveValue(SECRET);

  // Act: there is space again.
  await page.context().unroute('**/api/v1/staged-uploads/*');
  await dialog.getByRole('button', { name: 'Close' }).click();

  // Assert
  await expect(dialog.getByText('All changes are saved.')).toBeVisible();
  await dialog.getByRole('button', { name: 'Close' }).click();
  await expect(dialog).toHaveCount(0);
});
