// AZ-3938 (file browser) AC-2 on the web harness: create, rename, move and delete from the row menu each make one
// API call and the listing then shows the server's answer; a refused rename (name taken, invalid name, item gone)
// is shown next to the item and the listing is unchanged.
import type { Page, Request } from '@playwright/test';
import {
  createFolderInUi,
  entry,
  filesRegion,
  folderLoaded,
  openFilesPage,
  serverChildren,
  uploadInUi,
} from './harness/app';
import { expect, origin, test } from './harness/fixtures';

/** The state-changing node calls of the page, ids replaced, in the order sent. */
function nodeWrites(page: Page): string[] {
  const writes: string[] = [];
  page.on('request', (request: Request) => {
    const url = new URL(request.url());
    if (['GET', 'HEAD', 'OPTIONS'].includes(request.method())) return;
    if (!url.pathname.startsWith('/api/v1/nodes')) return;
    writes.push(`${request.method()} ${url.pathname.replace(/[0-9a-f-]{36}/g, '{id}')}`);
  });
  return writes;
}

function rowMenu(page: Page, name: string) {
  return {
    async open() {
      await filesRegion(page)
        .getByRole('button', { name: `Actions for ${name}`, exact: true })
        .click();
      return page.getByRole('menu', { name: `Actions for ${name}` });
    },
  };
}

async function renameInUi(page: Page, from: string, to: string) {
  const menu = await rowMenu(page, from).open();
  await menu.getByRole('menuitem', { name: 'Rename…' }).click();
  const dialog = page.getByRole('dialog', { name: `Rename ${from}` });
  await dialog.getByLabel('New name').fill(to);
  await dialog.getByRole('button', { name: 'Rename', exact: true }).click();
  return dialog;
}

const folderId = async (page: Page, name: string) =>
  ((await entry(page, name).getAttribute('href')) ?? '').replace('/folders/', '');

test('AC-2: create, rename, move and delete each make one call and show the server result', async ({
  page,
  account,
}) => {
  // Arrange
  await account.signIn(page);
  await openFilesPage(page);
  const home = `ops-${Date.now()}`;
  await createFolderInUi(page, home);
  await entry(page, home).click();
  await folderLoaded(page);
  const homeId = new URL(page.url()).pathname.replace('/folders/', '');
  await uploadInUi(page, 'one.txt', Buffer.from('one\n'));
  await expect(entry(page, 'one.txt')).toBeVisible();
  await uploadInUi(page, 'two.txt', Buffer.from('two\n'));
  await expect(entry(page, 'two.txt')).toBeVisible();
  const writes = nodeWrites(page);

  // Act + Assert: create folder "a"
  await createFolderInUi(page, 'a');
  await expect(entry(page, 'a')).toBeVisible();
  expect(writes.splice(0)).toEqual(['POST /api/v1/nodes']);
  const aId = await folderId(page, 'a');

  // Act + Assert: rename one.txt
  const dialog = await renameInUi(page, 'one.txt', 'renamed.txt');
  await expect(dialog).toBeHidden();
  await expect(entry(page, 'renamed.txt')).toBeVisible();
  await expect(entry(page, 'one.txt')).toHaveCount(0);
  expect(writes.splice(0)).toEqual(['PATCH /api/v1/nodes/{id}']);

  // Act + Assert: move renamed.txt into "a" with the folder picker
  const menu = await rowMenu(page, 'renamed.txt').open();
  await menu.getByRole('menuitem', { name: 'Move to…' }).click();
  const picker = page.getByRole('dialog', { name: 'Move renamed.txt' });
  await picker.getByRole('button', { name: 'a', exact: true }).click();
  await picker.getByRole('button', { name: 'Move here' }).click();
  await expect(picker).toBeHidden();
  await expect(entry(page, 'renamed.txt')).toHaveCount(0);
  expect(writes.splice(0)).toEqual(['PATCH /api/v1/nodes/{id}']);
  expect(await serverChildren(page, aId)).toEqual(['renamed.txt']);

  // Act + Assert: delete two.txt after the inline confirmation
  const second = await rowMenu(page, 'two.txt').open();
  await second.getByRole('menuitem', { name: 'Delete' }).click();
  expect(writes).toEqual([]);
  await page
    .getByRole('group', { name: 'Confirm delete' })
    .getByRole('button', { name: 'Delete' })
    .click();
  await expect(entry(page, 'two.txt')).toHaveCount(0);
  expect(writes.splice(0)).toEqual(['DELETE /api/v1/nodes/{id}']);
  expect(await serverChildren(page, homeId)).toEqual(['a']);
});

test('AC-2: a refused rename (name taken, invalid name, item gone) is shown next to the item and the listing is unchanged', async ({
  page,
  account,
}) => {
  // Arrange: no realtime channel, so the delete made elsewhere is not pushed and the page still lists the entry
  await page.routeWebSocket('**/api/v1/realtime', (socket) => socket.close());
  await account.signIn(page);
  await openFilesPage(page);
  const home = `refusals-${Date.now()}`;
  await createFolderInUi(page, home);
  await entry(page, home).click();
  await folderLoaded(page);
  const homeId = new URL(page.url()).pathname.replace('/folders/', '');
  await createFolderInUi(page, 'taken');
  await expect(entry(page, 'taken')).toBeVisible();
  await createFolderInUi(page, 'mine');
  await expect(entry(page, 'mine')).toBeVisible();
  await createFolderInUi(page, 'gone');
  await expect(entry(page, 'gone')).toBeVisible();
  const goneId = await folderId(page, 'gone');
  const writes = nodeWrites(page);

  // Act + Assert: the name is taken
  const taken = await renameInUi(page, 'mine', 'taken');
  await expect(
    taken.getByText('A file or folder with this name already exists here.'),
  ).toBeVisible();
  await expect(taken.getByLabel('New name')).toHaveAttribute('aria-invalid', 'true');
  await taken.getByLabel('New name').fill('mi/ne');
  await taken.getByRole('button', { name: 'Rename', exact: true }).click();
  await expect(taken.getByText('This name is not allowed.')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(taken).toBeHidden();

  // Act + Assert: deleted elsewhere while the page still lists it
  const removed = await page.request.delete(`/api/v1/nodes/${goneId}`, {
    headers: { Origin: origin },
  });
  expect(removed.status(), await removed.text()).toBe(204);
  const gone = await renameInUi(page, 'gone', 'gone-renamed');
  await expect(gone.getByText('This item no longer exists.')).toBeVisible();
  await page.keyboard.press('Escape');

  // Assert: one call per attempt, and neither the page nor the server changed a name
  expect(writes).toEqual([
    'PATCH /api/v1/nodes/{id}',
    'PATCH /api/v1/nodes/{id}',
    'PATCH /api/v1/nodes/{id}',
  ]);
  for (const name of ['taken', 'mine', 'gone']) await expect(entry(page, name)).toBeVisible();
  expect((await serverChildren(page, homeId)).sort()).toEqual(['mine', 'taken']);
});
