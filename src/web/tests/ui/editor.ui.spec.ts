// The text editor in a real Chromium under the site's own CSP (deploy/compose/csp.txt): CodeMirror's styles must work
// without a style element, the source of a page must stay text, and a language must load only for its own files.
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { LiveRoom, told } from '../support/liveRoom';
import { FakeApi } from './fakeApi';

const CSP = readFileSync('../../deploy/compose/csp.txt', 'utf8').trim();
const PAGE = '<!DOCTYPE html>\n<script>window.hostileRan = 1</script>\n<p onclick="x()">hi</p>\n';

async function open(page: Page, name: string, text: string) {
  const api = new FakeApi();
  api.tree.add(api.tree.root, { name, kind: 'file', size: text.length, media_type: null });
  const problems: string[] = [];
  const scripts: string[] = [];
  page.on('console', (message) => {
    if (/Content Security Policy/i.test(message.text())) problems.push(message.text());
  });
  page.on('pageerror', (error) => problems.push(String(error)));
  page.on('request', (request) => {
    if (request.resourceType() === 'script') scripts.push(request.url());
  });
  await api.attach(page.context());
  await page.route('**/*', async (route) => {
    if (route.request().resourceType() !== 'document') return route.fallback();
    const answer = await route.fetch();
    await route.fulfill({
      response: answer,
      headers: { ...answer.headers(), 'content-security-policy': CSP },
    });
  });
  let room: LiveRoom | undefined;
  await page.context().routeWebSocket(/\/nodes\/[^/]+\/live$/, (socket) => {
    room = new LiveRoom(text, (frame) => socket.send(Buffer.from(frame)));
    const live = room;
    socket.onMessage((data) => live.receive(new Uint8Array(data as Buffer)));
    live.greet();
  });
  await page.goto('/');
  await page.getByRole('row', { name }).dblclick();
  const dialog = page.getByRole('dialog', { name });
  const box = dialog.getByRole('textbox', { name: `Text of ${name}` });
  await expect(box).toBeVisible();
  return { dialog, box, room: room as unknown as LiveRoom, problems, scripts };
}

test('edits the source of a page with colours, line numbers and search, and runs none of it', async ({
  page,
}) => {
  // Arrange
  const { dialog, box, room, problems } = await open(page, 'page.html', PAGE);

  // Act
  await box.press('Control+End');
  await page.keyboard.type('<b>new</b>');
  await expect.poll(() => room.text).toContain('new</b>');
  room.edit((text) => text.insert(0, '<!-- theirs -->\n'));
  await expect(box).toContainText('theirs');
  const tag = box.getByText('script', { exact: true }).first();
  const colours = await tag.evaluate((el) => [
    getComputedStyle(el).color,
    getComputedStyle(el.closest('.cm-content') as Element).color,
  ]);
  await page.keyboard.press('Control+f');
  await dialog.getByPlaceholder('Find').pressSequentially('theirs');
  await expect(box.locator('.cm-searchMatch')).toHaveText('theirs');
  await page.screenshot({ path: `${process.env.UI_SHOTS ?? test.info().outputDir}/editor.png` });
  await page.keyboard.press('Tab');
  await expect(dialog.getByRole('button', { name: 'Next', exact: true })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Escape');

  // Assert
  await expect(dialog).toBeVisible();
  await expect(dialog.getByPlaceholder('Find')).toHaveCount(0);
  await expect(dialog.locator('.cm-lineNumbers')).toBeVisible();
  expect(colours[0]).not.toBe(colours[1]);
  expect(await page.evaluate(() => (window as { hostileRan?: number }).hostileRan)).toBeUndefined();
  expect(problems).toEqual([]);
});

test('loads no language for plain text and names the others at their cursors', async ({ page }) => {
  // Arrange
  const { dialog, box, room, problems, scripts } = await open(page, 'notes.txt', 'one\ntwo\n');

  // Act
  await box.press('Control+Home');
  await page.keyboard.press('Shift+ArrowRight');
  await expect.poll(() => room.cursors.length).toBeGreaterThan(0);
  const cursor = room.cursors.at(-1) as Uint8Array;
  room.tell(told.person(2, 'Olena'));
  room.tell(told.cursorOf(2, cursor));

  // Assert
  await expect(dialog.getByText('Also here: Olena')).toBeVisible();
  await expect(box.locator('.cm-person-name')).toHaveText('Olena');
  // The page (2), the editor, its libraries, and what it shares with the other editors (2): no language, no office engine.
  expect(scripts).toHaveLength(6);
  expect(problems).toEqual([]);
});
