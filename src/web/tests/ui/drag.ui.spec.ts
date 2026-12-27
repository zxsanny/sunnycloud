// AZ-4932 in one real Chromium: only a browser makes the events of a drag itself. The API is the fake of the unit tests.
import { expect, test } from '@playwright/test';
import { FakeApi } from './fakeApi';

test('drags two selected files onto a folder', async ({ page }) => {
  // Arrange
  const api = new FakeApi();
  const folder = api.tree.add(api.tree.root, { name: 'Trip', kind: 'folder' });
  const files = ['a.txt', 'b.txt'].map((name) =>
    api.tree.add(api.tree.root, { name, kind: 'file' }),
  );
  const other = api.tree.add(api.tree.root, { name: 'c.txt', kind: 'file' });
  await api.attach(page.context());
  await page.goto('/');
  await page.getByRole('row', { name: 'a.txt' }).click();
  await page.getByRole('row', { name: 'b.txt' }).click({ modifiers: ['Control'] });

  // Act
  await page.getByRole('row', { name: 'b.txt' }).dragTo(page.getByRole('row', { name: 'Trip' }));

  // Assert
  await expect(page.getByRole('row', { name: /^[ab]\.txt/ })).toHaveCount(0);
  await expect(page.getByRole('row', { name: 'c.txt' })).toBeVisible();
  const parents = files.map(({ node_id }) => api.tree.nodes.get(node_id)?.parent_id);
  expect(parents).toEqual([folder.node_id, folder.node_id]);
  expect(api.tree.nodes.get(other.node_id)?.parent_id).toBe(api.tree.root.node_id);
});
