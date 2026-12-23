// The Word editor in a real Chromium under the site's own CSP (deploy/compose/csp.txt): the engine must start without
// eval or a style element, nothing may be asked of another host, and what one person types must reach the other.
import { readFileSync } from 'node:fs';
import { expect, test, type Browser } from '@playwright/test';
import { emptyDocx, WordRoom } from '../support/wordRoom';
import { FakeApi } from './fakeApi';

const CSP = readFileSync('../../deploy/compose/csp.txt', 'utf8').trim();
const NAME = 'plan.docx';

async function person(browser: Browser, room: WordRoom, who: string) {
  const context = await browser.newContext();
  const page = await context.newPage();
  const api = new FakeApi();
  api.tree.add(api.tree.root, { name: NAME, kind: 'file', size: 1, media_type: null });
  const problems: string[] = [];
  page.on('console', (message) => {
    if (/Content Security Policy/i.test(message.text())) problems.push(message.text());
  });
  page.on('pageerror', (error) => problems.push(String(error)));
  page.on('request', (request) => {
    if (!/^(blob:|data:|https?:\/\/localhost)/.test(request.url())) problems.push(request.url());
  });
  await api.attach(context);
  await page.route('**/*', async (route) => {
    if (route.request().resourceType() !== 'document') return route.fallback();
    const answer = await route.fetch();
    await route.fulfill({
      response: answer,
      headers: { ...answer.headers(), 'content-security-policy': CSP },
    });
  });
  await context.routeWebSocket(/\/nodes\/[^/]+\/live$/, (socket) => {
    const receive = room.enter(who, (frame) => socket.send(frame));
    socket.onMessage((data) => receive(data as Buffer));
  });
  await page.goto('/');
  await page.getByRole('row', { name: NAME }).dblclick();
  const dialog = page.getByRole('dialog', { name: NAME });
  const box = dialog.getByRole('textbox', { name: `Text of ${NAME}` });
  await expect(box).toBeFocused();
  return { page, dialog, box, problems };
}

test('two people write and format one new Word document', async ({ browser }) => {
  // Arrange
  const room = await WordRoom.of(emptyDocx());
  const ann = await person(browser, room, 'Ann');
  const bob = await person(browser, room, 'Bob');

  // Act
  await ann.dialog.getByLabel('Style').selectOption('Heading 1');
  await ann.page.keyboard.type('Наш план');
  await ann.page.keyboard.press('Enter');
  await ann.dialog.getByRole('button', { name: 'Bulleted list' }).click();
  await ann.page.keyboard.type('Buy ');
  await ann.page.keyboard.press('Control+b');
  await ann.page.keyboard.type('milk');
  await expect.poll(() => room.text).toEqual(['Наш план', 'Buy milk']);
  await bob.page.keyboard.press('Control+End');
  await expect(bob.box).toHaveValue(/Buy milk$/);
  await bob.page.keyboard.type(' and tea');

  // Assert
  await expect(ann.box).toHaveValue(/Buy milk and tea$/);
  expect(room.has('bold')).toBe(true);
  await expect(ann.dialog.getByText('Bob', { exact: true })).toBeVisible();
  await expect(bob.dialog.getByRole('button', { name: 'Bulleted list' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await ann.page.screenshot({
    path: `${process.env.UI_SHOTS ?? test.info().outputDir}/word.png`,
  });
  expect([...ann.problems, ...bob.problems]).toEqual([]);
});
