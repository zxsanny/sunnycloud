// The Files page in one real Chromium: on a narrow page the toolbar buttons are icons with a caption on hover and
// keyboard focus; in the photo grid folders are low tiles, with the name right of the icon, above the files.
import { expect, test, type Page } from '@playwright/test';
import { FakeApi } from './fakeApi';

const LABELS = ['New folder', 'Upload files', 'Upload folder'];

async function open(page: Page, width: number) {
  const api = new FakeApi();
  for (const name of ['alpha', 'mid', 'zulu', 'a folder with a very long name that cannot fit'])
    api.tree.add(api.tree.root, { name, kind: 'folder' });
  for (const name of ['beta.txt', 'notes.txt']) api.tree.add(api.tree.root, { name, kind: 'file' });
  await api.attach(page.context());
  await page.setViewportSize({ width, height: 700 });
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'New folder' })).toBeEnabled();
}

for (const width of [375, 888, 1100]) {
  test(`at ${width} px the toolbar buttons are icons with a caption`, async ({ page }) => {
    // Arrange
    await open(page, width);

    for (const label of LABELS) {
      const button = page.getByRole('button', { name: label });
      const caption = button.getByText(label);
      expect((await button.boundingBox())?.width).toBe(40);
      await expect(caption).toHaveCSS('opacity', '0');

      // Act
      await button.hover();

      // Assert
      await expect(caption).toHaveCSS('opacity', '1');
      if (label === 'Upload files')
        await page.screenshot({ path: test.info().outputPath(`toolbar-${width}.png`) });
      await page.mouse.move(0, 0);
      await expect(caption).toHaveCSS('opacity', '0');
    }
    await page.getByRole('button', { name: 'Photo grid' }).focus();
    await page.keyboard.press('Tab');
    const first = page.getByRole('button', { name: 'New folder' });
    await expect(first.getByText('New folder')).toHaveCSS('opacity', '1');
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBe(0);
  });
}

test('at 1280 px the toolbar buttons show their labels', async ({ page }) => {
  // Act
  await open(page, 1280);

  // Assert
  for (const label of LABELS) {
    const button = page.getByRole('button', { name: label });
    await expect(button.getByText(label)).toHaveCSS('opacity', '1');
    expect((await button.boundingBox())?.width).toBeGreaterThan(100);
  }
});

for (const width of [375, 888, 1280]) {
  test(`at ${width} px the grid shows folders as low tiles above the files`, async ({ page }) => {
    // Arrange
    await open(page, width);

    // Act
    await page.getByRole('button', { name: 'Photo grid' }).click();

    // Assert
    const zulu = page.getByRole('row', { name: 'zulu' });
    const beta = page.getByRole('row', { name: 'beta.txt' });
    const folder = await zulu.boundingBox();
    const file = await beta.boundingBox();
    const icon = await zulu.getByLabel('Folder').boundingBox();
    const name = await zulu.getByText('zulu').boundingBox();
    if (!folder || !file || !icon || !name) throw new Error('a tile is not shown');
    expect(folder.height).toBe(48);
    expect(file.y).toBe(folder.y + folder.height + 24);
    expect(name.x).toBeGreaterThan(icon.x + icon.width);

    // Act: down from the last folder goes to a file, and back up to a folder.
    await zulu.click();
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('row', { selected: true })).toHaveAccessibleName(/\.txt$/);
    await page.keyboard.press('ArrowUp');
    await expect(page.getByRole('row', { selected: true })).not.toHaveAccessibleName(/\.txt$/);
    await page.screenshot({ path: test.info().outputPath(`grid-${width}.png`) });
  });
}

test('the grid shows a folder that sorts after 1,000 files at once, and scrolling adds none', async ({
  page,
}) => {
  // Arrange
  const api = new FakeApi();
  for (let i = 0; i < 1000; i += 1)
    api.tree.add(api.tree.root, { name: `f-${String(i).padStart(4, '0')}`, kind: 'file' });
  for (const name of ['alpha', 'zulu']) api.tree.add(api.tree.root, { name, kind: 'folder' });
  await api.attach(page.context());
  await page.setViewportSize({ width: 1280, height: 700 });
  await page.goto('/');

  // Act
  await page.getByRole('button', { name: 'Photo grid' }).click();

  // Assert
  const tiles = page.getByRole('rowgroup', { name: 'Folders' });
  await expect(tiles.getByRole('row')).toHaveText([/alpha/, /zulu/]);
  const top = await page.getByRole('row', { name: 'f-0000' }).boundingBox();
  await page.screenshot({ path: test.info().outputPath('grid-1000.png') });
  await expect(async () => {
    await page.mouse.wheel(0, 20_000);
    await expect(page.getByRole('row', { name: 'f-0999' })).toBeVisible({ timeout: 200 });
  }).toPass();
  await page.evaluate(() => window.scrollTo(0, 0));
  await expect(tiles.getByRole('row')).toHaveText([/alpha/, /zulu/]);
  expect(await page.getByRole('row', { name: 'f-0000' }).boundingBox()).toEqual(top);
});
