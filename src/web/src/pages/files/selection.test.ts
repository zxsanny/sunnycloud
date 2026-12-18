import { describe, expect, it } from 'vitest';
import type { NodeView } from '$lib/api';
import { Selection } from './selection.svelte';

const items = ['a', 'b', 'c', 'd', 'e', 'f', 'g'].map(
  (name) => ({ node_id: name, name, kind: 'file' }) as NodeView,
);
const none = { ctrl: false, shift: false };
const ctrl = { ctrl: true, shift: false };
const shift = { ctrl: false, shift: true };
const selected = (selection: Selection) => selection.pick(items).map((node) => node.node_id);

describe('selecting like a file manager (AZ-4701)', () => {
  it('selects one item on a click and adds or removes one on Ctrl+click (AC-1)', () => {
    // Arrange
    const selection = new Selection();

    // Act
    selection.click(items, 0, none);
    selection.click(items, 2, ctrl);
    selection.click(items, 3, ctrl);
    selection.click(items, 3, ctrl);

    // Assert
    expect(selected(selection)).toEqual(['a', 'c']);
    expect(selection.cursor).toBe('d');
  });

  it('a plain click replaces the selection', () => {
    // Arrange
    const selection = new Selection();
    selection.click(items, 0, none);
    selection.click(items, 1, ctrl);

    // Act
    selection.click(items, 4, none);

    // Assert
    expect(selected(selection)).toEqual(['e']);
  });

  it('selects the range from the last clicked item on Shift+click, in either direction (AC-2)', () => {
    // Arrange
    const selection = new Selection();
    selection.click(items, 3, none);

    // Act
    selection.click(items, 1, shift);
    const upwards = selected(selection);
    selection.click(items, 5, shift);

    // Assert
    expect(upwards).toEqual(['b', 'c', 'd']);
    expect(selected(selection)).toEqual(['d', 'e', 'f']);
  });

  it('adds a range on Ctrl+Shift+click and keeps what was selected', () => {
    // Arrange
    const selection = new Selection();
    selection.click(items, 0, none);
    selection.click(items, 4, ctrl);

    // Act
    selection.click(items, 6, { ctrl: true, shift: true });

    // Assert
    expect(selected(selection)).toEqual(['a', 'e', 'f', 'g']);
  });

  it('moves the selection with the arrow keys and extends it with Shift (AC-4)', () => {
    // Arrange
    const selection = new Selection();
    selection.click(items, 1, none);

    // Act
    selection.move(items, 1, none);
    const moved = selected(selection);
    selection.move(items, 1, shift);

    // Assert
    expect(moved).toEqual(['c']);
    expect(selected(selection)).toEqual(['c', 'd']);
    expect(selection.cursor).toBe('d');
  });

  it('moves by a line of tiles in the grid and stops at the ends', () => {
    // Arrange
    const selection = new Selection();
    selection.click(items, 1, none);

    // Act
    const down = selection.move(items, 3, none);
    const end = selection.move(items, 3, none);
    const start = selection.move(items, -items.length, none);

    // Assert
    expect([down, end, start]).toEqual([4, 6, 0]);
    expect(selected(selection)).toEqual(['a']);
  });

  it('moves only the focus on Ctrl+arrow, so Ctrl+Space can add the item', () => {
    // Arrange
    const selection = new Selection();
    selection.click(items, 0, none);

    // Act
    selection.move(items, 2, ctrl);
    const before = selected(selection);
    selection.toggle(selection.cursor as string);

    // Assert
    expect(before).toEqual(['a']);
    expect(selected(selection)).toEqual(['a', 'c']);
  });

  it('starts at the first item when nothing has the focus, at the last one going up', () => {
    // Arrange
    const down = new Selection();
    const up = new Selection();

    // Act
    down.move(items, 1, none);
    up.move(items, -1, none);

    // Assert
    expect(selected(down)).toEqual(['a']);
    expect(selected(up)).toEqual(['g']);
  });

  it('asks the view to scroll for keys, not for clicks on a visible item', () => {
    // Arrange
    const selection = new Selection();

    // Act
    selection.click(items, 2, none);
    const afterClick = selection.revealed;
    selection.move(items, 1, shift);

    // Assert
    expect(afterClick).toBe(0);
    expect(selection.revealed).toBe(1);
  });
});
