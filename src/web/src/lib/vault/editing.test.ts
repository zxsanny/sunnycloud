import { beforeEach, expect, it, vi } from 'vitest';
import { VaultServer, browser } from '../../../tests/support/vault';
import type { NodeView } from '$lib/api';

const running = new AbortController().signal;

beforeEach(() => localStorage.clear());

async function withFile(content: string) {
  const server = new VaultServer();
  const page = browser(server);
  await page.store.startCreate();
  await page.store.create('correct horse battery staple wagon', 'Vault');
  page.store.recoveryKeySaved();
  const root = page.store.rootId ?? '';
  page.store.addFiles([new File([content], 'Budget.xlsx')], root);
  await vi.waitFor(() => expect(server.nodes.some((node) => node.kind === 'file')).toBe(true));
  const node = server.nodes.find(({ kind }) => kind === 'file') as NodeView;
  return { server, page, node };
}

async function textOf(page: ReturnType<typeof browser>, node: NodeView) {
  const read = await page.store.openFile(node).read();
  return read.ok ? await read.value.content.text() : read.failure.code;
}

it('stores an edited file encrypted, as the next version under the same name', async () => {
  // Arrange
  const { server, page, node } = await withFile('one');
  const base = node.current_revision ?? '';
  const name = node.name;
  const before = server.contentOf(node);

  // Act
  const saved = await page.store.openFile(node).save(new Blob(['two, edited']), base, running);

  // Assert
  expect(saved.ok && saved.value.ok).toBe(true);
  expect(server.saves).toEqual([expect.objectContaining({ name, baseRevision: base })]);
  expect(await textOf(page, node)).toBe('two, edited');
  const after = server.contentOf(node);
  expect(new TextDecoder().decode(after.bytes)).not.toContain('edited');
  expect(after.meta).not.toEqual(before.meta);
  await page.store.openNames([node]);
  expect(page.store.labelOf(node)).toBe('Budget.xlsx');
});

it('stores nothing once the vault is locked', async () => {
  // Arrange
  const { server, page, node } = await withFile('one');
  page.store.lock();

  // Act
  const saved = await page.store
    .openFile(node)
    .save(new Blob(['two']), node.current_revision ?? '', running);

  // Assert
  expect(saved.ok).toBe(false);
  expect(server.saves).toEqual([]);
});

it('stands on its own save when only the answer to that was lost', async () => {
  // Arrange
  const { server, page, node } = await withFile('one');
  const base = node.current_revision ?? '';
  const file = page.store.openFile(node);
  server.loseAnswer = true;
  const lost = await file.save(new Blob(['two']), base, running);
  const landed = node.current_revision;
  server.loseAnswer = false;

  // Act
  await file.save(new Blob(['three']), base, running);

  // Assert
  expect(lost.ok && lost.value.ok).toBe(false);
  expect(server.saves.map(({ baseRevision }) => baseRevision)).toEqual([base, landed]);
});

it('does not take the version of somebody else for its own save', async () => {
  // Arrange
  const { server, page, node } = await withFile('one');
  const base = node.current_revision ?? '';
  const file = page.store.openFile(node);
  server.loseAnswer = true;
  await file.save(new Blob(['two']), base, running);
  server.loseAnswer = false;
  await page.store.openFile(node).save(new Blob(['theirs']), node.current_revision ?? '', running);

  // Act
  await file.save(new Blob(['three']), base, running);

  // Assert
  expect(server.saves.at(-1)?.baseRevision).toBe(base);
});

it('sends nothing when the changes were discarded meanwhile', async () => {
  // Arrange
  const { server, page, node } = await withFile('one');
  const discarded = AbortSignal.abort();

  // Act
  await page.store.openFile(node).save(new Blob(['two']), node.current_revision ?? '', discarded);

  // Assert
  expect(server.saves).toEqual([]);
});
