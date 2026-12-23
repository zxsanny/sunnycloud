import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer, makeNode } from '../../../tests/support/treeServer';
import type { NodeView } from '$lib/api';
import { folderStore } from '$lib/files';
import type { VaultEntry } from '$lib/vault';
import { rowRefusals } from '../files/refusals.svelte';
import SelectionBar from '../files/SelectionBar.svelte';
import { Selection } from '../files/selection.svelte';
import VaultFileList from './VaultFileList.svelte';

const entry = (label: string | null, kind: 'file' | 'folder' = 'file'): VaultEntry => ({
  node: makeNode({ name: `sealed ${label}`, kind, vault: true }) as NodeView,
  label,
});

function show(entries: VaultEntry[]) {
  const selection = new Selection();
  const onopen = vi.fn();
  render(VaultFileList, {
    entries,
    title: 'Family',
    editable: true,
    selection,
    onopen,
    onrename: vi.fn(),
    onmove: vi.fn(),
  });
  return { selection, onopen, user: userEvent.setup() };
}

const row = (name: string) => screen.getByRole('row', { name });
const selectedNames = () =>
  screen
    .getAllByRole('row')
    .filter((item) => item.getAttribute('aria-selected') === 'true')
    .map((item) => item.getAttribute('aria-label'));

afterEach(() => rowRefusals.clear());

describe('the open vault as a file manager (AZ-4761)', () => {
  it('selects with a click, Ctrl and Shift, and opens nothing (AC-1, AC-2)', async () => {
    // Arrange
    const { onopen, user } = show(['a', 'b', 'c', 'd'].map((name) => entry(name)));

    // Act
    await user.click(row('a'));
    const one = selectedNames();
    await user.keyboard('{Control>}');
    await user.click(row('c'));
    await user.keyboard('{/Control}');
    const two = selectedNames();
    await user.keyboard('{Shift>}');
    await user.click(row('d'));
    await user.keyboard('{/Shift}');
    const range = selectedNames();

    // Assert
    expect(one).toEqual(['a']);
    expect(two).toEqual(['a', 'c']);
    expect(range).toEqual(['c', 'd']);
    expect(onopen).not.toHaveBeenCalled();
  });

  it('opens with a double click, but not what has an unreadable name (AC-3)', async () => {
    // Arrange
    const entries = [entry('Papers', 'folder'), entry('a'), entry(null)];
    const { onopen, user } = show(entries);

    // Act
    await user.dblClick(row('Papers'));
    await user.dblClick(row('a'));
    await user.dblClick(row('A name that cannot be read'));

    // Assert
    expect(onopen.mock.calls).toEqual([[entries[0]?.node], [entries[1]?.node]]);
    expect(selectedNames()).toEqual(['A name that cannot be read']);
  });

  it('moves and extends the selection with the arrow keys; Enter opens once per press (AC-4)', async () => {
    // Arrange
    const entries = ['a', 'b', 'c'].map((name) => entry(name));
    const { onopen, user } = show(entries);
    await user.click(row('a'));

    // Act
    await user.keyboard('{ArrowDown}');
    const moved = selectedNames();
    await user.keyboard('{Shift>}{ArrowDown}{/Shift}');
    const extended = selectedNames();
    await user.keyboard('{Enter>3/}');

    // Assert
    expect(moved).toEqual(['b']);
    expect(extended).toEqual(['b', 'c']);
    expect(onopen.mock.calls).toEqual([[entries[2]?.node]]);
  });

  it('keeps the selection when the menu of a row is used, and shows a refusal on its row', async () => {
    // Arrange
    const entries = [entry('a'), entry('b')];
    const { onopen, user } = show(entries);
    await user.click(row('a'));

    // Act
    await user.dblClick(screen.getByRole('button', { name: 'Actions for b' }));
    rowRefusals.set(entries[1]?.node.node_id ?? '', 'You cannot move this item.');

    // Assert
    expect(selectedNames()).toEqual(['a']);
    expect(onopen).not.toHaveBeenCalled();
    expect(await screen.findByRole('alert')).toHaveTextContent('You cannot move this item.');
  });
});

describe('the bar over what is selected in the vault (AZ-4761)', () => {
  let server: TreeServer;
  beforeEach(() => {
    server = new TreeServer();
    vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  });
  afterEach(() => vi.unstubAllGlobals());

  async function bar(movable: boolean) {
    const top = server.add(server.root, { name: 'Family', kind: 'folder', vault: true });
    for (const name of ['sealed a', 'sealed b', 'sealed c'])
      server.add(top, { name, kind: 'file' });
    await folderStore.open(top.node_id);
    const selection = new Selection();
    for (const node of folderStore.items.slice(0, 2)) selection.toggle(node.node_id);
    render(SelectionBar, {
      selection,
      loaded: folderStore.items,
      movable: () => movable,
      mover: createRawSnippet((nodes: () => NodeView[]) => ({
        render: () => `<p>Moving ${nodes().length}</p>`,
      })),
    });
    return { top, user: userEvent.setup() };
  }

  it('deletes them after the ordinary question, not the one for a whole vault (AC-5)', async () => {
    // Arrange
    const { top, user } = await bar(true);

    // Act
    await user.click(screen.getByRole('button', { name: 'Delete' }));
    const question = screen.getByRole('group', { name: 'Confirm delete of the selection' });
    const asked = question.textContent;
    await user.click(screen.getByRole('button', { name: 'Delete' }));

    // Assert
    expect(asked).toContain('Delete 2 items?');
    await vi.waitFor(() =>
      expect(server.childrenOf(top.node_id).map((node) => node.name)).toEqual(['sealed c']),
    );
  });

  it('moves them with the dialog of the vault', async () => {
    // Arrange
    const { user } = await bar(true);

    // Act
    await user.click(screen.getByRole('button', { name: 'Move to…' }));

    // Assert
    expect(screen.getByText('Moving 2')).toBeInTheDocument();
  });

  it('offers no move when a name among them cannot be read (AC-6)', async () => {
    // Act
    await bar(false);

    // Assert
    expect(screen.queryByRole('button', { name: 'Move to…' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Delete' })).toBeInTheDocument();
  });
});
