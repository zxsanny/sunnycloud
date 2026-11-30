import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { makeNode } from '../../../tests/support/treeServer';
import RowHarness from './fixtures/RowHarness.svelte';
import { rowDialog } from './rowDialog.svelte';

const FILE = makeNode({ name: 'notes.txt', kind: 'file' });

afterEach(() => (rowDialog.current = null));

describe('a dialog opened from a row menu', () => {
  it('stays open with what was typed when its row leaves the rendered window', async () => {
    // Arrange
    const user = userEvent.setup();
    const view = render(RowHarness, { node: FILE });
    await user.click(screen.getByRole('button', { name: 'Actions for notes.txt' }));
    await user.click(screen.getByRole('menuitem', { name: 'Rename…' }));
    const field = await screen.findByRole('textbox');
    await user.clear(field);
    await user.type(field, 'renamed.txt');

    // Act
    await view.rerender({ node: FILE, row: false });

    // Assert
    expect(screen.queryByRole('button', { name: 'Actions for notes.txt' })).toBeNull();
    expect(screen.getByRole('dialog', { name: 'Rename notes.txt' })).toBeVisible();
    expect(screen.getByRole('textbox')).toHaveValue('renamed.txt');
  });

  it('closes when the page that draws it goes away', async () => {
    // Arrange
    const user = userEvent.setup();
    const view = render(RowHarness, { node: FILE });
    await user.click(screen.getByRole('button', { name: 'Actions for notes.txt' }));
    await user.click(screen.getByRole('menuitem', { name: 'Rename…' }));
    await screen.findByRole('dialog', { name: 'Rename notes.txt' });

    // Act
    view.unmount();

    // Assert
    expect(rowDialog.current).toBeNull();
  });
});
