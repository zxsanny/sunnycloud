import { describe, expect, it } from 'vitest';
import type { Result, TrashItem, TrashPage, TrashRestored } from '$lib/api';
import { Trash } from './trash.svelte';

const item = (id: string): TrashItem => ({
  node_id: id,
  parent_id: 'root',
  kind: 'file',
  name: `${id}.txt`,
  size: 10,
  deleted_at: '2026-12-18T10:00:00.000000Z',
  restorable_until: '2027-01-17T10:00:00.000000Z',
  vault: false,
});

const ok = <T>(value: T): Promise<Result<T>> => Promise.resolve({ ok: true, value });
const refused = <T>(code: string): Promise<Result<T>> =>
  Promise.resolve({
    ok: false,
    error: { kind: 'http', code, status: 404, retryAfterSeconds: null } as never,
  });

/** A server whose trash holds `pages`, one per call in order. */
function fakeApi(pages: TrashPage[]) {
  const calls: string[] = [];
  let at = 0;
  return {
    calls,
    api: {
      getTrashItems: (after?: string | null) => {
        calls.push(`list ${after ?? 'first'}`);
        return ok(pages[Math.min(at++, pages.length - 1)] as TrashPage);
      },
      postTrashRestoration: (id: string) => {
        calls.push(`restore ${id}`);
        return id === 'gone'
          ? refused<TrashRestored>('not_found')
          : ok({
              node_id: id,
              parent_id: 'root',
              name: id,
              placement: 'original',
              nodes: 1,
            } as TrashRestored);
      },
      deleteTrashItem: (id: string) => {
        calls.push(`erase ${id}`);
        return ok(undefined as never);
      },
      deleteTrashItems: () => {
        calls.push('empty');
        return ok({ erased: 2 });
      },
    },
  };
}

describe('the trash', () => {
  it('shows the next page after the first without repeating an item both pages hold', async () => {
    // Arrange
    const { api } = fakeApi([
      { items: [item('a'), item('b')], next: 'k1' },
      { items: [item('b'), item('c')], next: null },
    ]);
    const trash = new Trash(api as never);
    await trash.load();

    // Act
    await trash.more();

    // Assert
    expect(trash.items.map((each) => each.node_id)).toEqual(['a', 'b', 'c']);
    expect(trash.next).toBeNull();
  });

  it('drops a restored or erased item at once and keeps one the server refused', async () => {
    // Arrange
    const { api } = fakeApi([{ items: [item('a'), item('gone'), item('c')], next: null }]);
    const trash = new Trash(api as never);
    await trash.load();

    // Act
    const restored = await trash.restore('a');
    const refusedOne = await trash.restore('gone');
    await trash.erase('c');

    // Assert
    expect(restored.ok).toBe(true);
    expect(refusedOne.ok).toBe(false);
    expect(trash.items.map((each) => each.node_id)).toEqual(['gone']);
  });

  it('reads the list again after emptying it and reports how many items went', async () => {
    // Arrange
    const { api, calls } = fakeApi([
      { items: [item('a'), item('b')], next: null },
      { items: [], next: null },
    ]);
    const trash = new Trash(api as never);
    await trash.load();

    // Act
    const emptied = await trash.empty();

    // Assert
    expect(emptied).toEqual({ ok: true, value: 2 });
    expect(trash.items).toEqual([]);
    expect(calls).toEqual(['list first', 'empty', 'list first']);
  });
});
