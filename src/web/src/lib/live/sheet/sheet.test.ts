import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { engineHere, SheetRoom } from '../../../../tests/support/excel';
import { FakeSocket } from '../../../../tests/support/fakeSocket';
import type { NodeView } from '$lib/api';
import type { SaveResult, SaveTarget } from '$lib/transfer';
import { Desk } from './desk.svelte';
import { LiveSheet } from './liveSheet.svelte';
import type { Edit } from './protocol';

const REVISION = '0190aaaa-0000-7000-8000-00000000f002';
const SAVED = '0190aaaa-0000-7000-8000-00000000f003';
const node = {
  node_id: 'n1',
  parent_id: 'p1',
  name: 'book.xlsx',
  current_revision: REVISION,
} as NodeView;

let file: Uint8Array;
let room: SheetRoom;
let live: LiveSheet;
const store = vi.fn<(content: Blob, target: SaveTarget) => Promise<SaveResult>>();

class RoomSocket extends FakeSocket {
  override send(data: Uint8Array) {
    super.send(data);
    room.receive(data);
  }
}

function letIn() {
  FakeSocket.last.open();
  room.greet();
}
const typed = (row: number, col: number, input: string): Edit => ({
  type: 'cells',
  sheet: 0,
  cells: [{ row, col, input }],
});
const rowsIn = (at: number, count = 1): Edit => ({
  type: 'lines',
  sheet: 0,
  axis: 'rows',
  at,
  count,
  insert: true,
});
const input = async (row: number, col: number) => {
  const look = await live.ask('look', 0, row, col, { row, col, toRow: row, toCol: col });
  return look.input;
};
const sent = () => room.log.map((entry) => JSON.parse(new TextDecoder().decode(entry)).act);

/** The desk of a workbook that is open and empty. */
async function opened(): Promise<Desk> {
  letIn();
  await vi.waitFor(() => expect(live.shown).toBe(true));
  const desk = new Desk(live);
  await vi.waitFor(() => expect(desk.look).not.toBeNull());
  return desk;
}

beforeEach(async () => {
  const { blankXlsx } = await import('../../../pages/files/blankOffice');
  file = new Uint8Array(await (await blankXlsx()).arrayBuffer());
  FakeSocket.reset();
  store.mockReset();
  room = new SheetRoom(file, (frame) => FakeSocket.last.deliver(frame));
  live = new LiveSheet({
    node,
    shareId: null,
    store,
    checkSession: () => Promise.resolve(),
    socket: (url) => new RoomSocket(url),
    worker: engineHere,
  });
});
afterEach(() => live?.close());

describe('a workbook that several people edit', () => {
  it('shows an edit at once and counts it as kept when the server has it', async () => {
    // Arrange
    await opened();
    room.confirms = false;

    // Act
    await live.edit(live.version, typed(0, 0, '=1+1'));
    const before = [await input(0, 0), live.waiting];
    await vi.waitFor(() => expect(room.held).toHaveLength(1));
    room.confirm();

    // Assert
    expect(before).toEqual(['=1+1', 1]);
    await vi.waitFor(() => expect(live.waiting).toBe(0));
  });

  it('sends one edit at a time and the next when that is confirmed', async () => {
    // Arrange
    await opened();
    room.confirms = false;

    // Act
    await live.edit(live.version, typed(0, 0, 'a'));
    await live.edit(live.version, typed(1, 0, 'b'));
    await vi.waitFor(() => expect(room.held).toHaveLength(1));
    room.confirm();

    // Assert
    await vi.waitFor(() => expect(room.held).toHaveLength(1));
    room.confirm();
    await vi.waitFor(() => expect(live.waiting).toBe(0));
    expect(sent()).toEqual([
      { edit: expect.objectContaining({ cells: [expect.objectContaining({ input: 'a' })] }) },
      { edit: expect.objectContaining({ cells: [expect.objectContaining({ input: 'b' })] }) },
    ]);
  });

  it('takes a refused edit back and tells why', async () => {
    // Arrange
    await opened();
    room.confirms = false;
    await live.edit(live.version, typed(0, 0, 'x'));
    await vi.waitFor(() => expect(room.held).toHaveLength(1));

    // Act
    room.refuse('impossible: a table is there');

    // Assert
    await vi.waitFor(() =>
      expect(live.problem).toEqual({ why: 'impossible', reason: 'a table is there' }),
    );
    expect([await input(0, 0), live.waiting]).toEqual(['', 0]);
  });

  it('keeps the next edit when one that had arrived is sent again and refused', async () => {
    // Arrange
    await opened();
    room.confirms = false;
    await live.edit(live.version, typed(0, 0, 'x'));
    await live.edit(live.version, typed(1, 0, 'y'));
    await vi.waitFor(() => expect(room.held).toHaveLength(1));

    // Act: it comes back as an entry of the log, and only then the answer to the second one.
    room.arrived();
    await vi.waitFor(() => expect(room.held).toHaveLength(2));
    room.refuse('nothing');
    room.confirm();

    // Assert
    await vi.waitFor(() => expect(live.waiting).toBe(0));
    expect([await input(0, 0), await input(1, 0)]).toEqual(['x', 'y']);
    expect(live.problem).toBeNull();
  });

  it('undoes an edit only after the server has confirmed it', async () => {
    // Arrange
    await opened();
    room.confirms = false;
    await live.edit(live.version, typed(0, 0, 'x'));
    await vi.waitFor(() => expect(room.held).toHaveLength(1));

    // Act
    live.undo();
    room.confirms = true;
    room.confirm();

    // Assert
    await vi.waitFor(() => expect(sent().at(-1)).toEqual({ undo: 0 }));
    await vi.waitFor(async () => expect(await input(0, 0)).toBe(''));
    expect(live.canRedo).toBe(true);
  });

  it('sends what was typed offline when the connection is back', async () => {
    // Arrange
    await opened();
    dispatchEvent(new Event('offline'));

    // Act
    await live.edit(live.version, typed(2, 0, 'offline'));
    dispatchEvent(new Event('online'));
    letIn();

    // Assert
    await vi.waitFor(() => expect(room.log).toHaveLength(1));
    await vi.waitFor(() => expect(live.waiting).toBe(0));
    expect(await input(2, 0)).toBe('offline');
  });

  it('stores edits left over from an ended room as a version of the file', async () => {
    // Arrange
    await opened();
    room.confirms = false;
    await live.edit(live.version, typed(0, 0, 'left over'));
    store.mockResolvedValue({
      ok: true,
      value: { revisionId: SAVED, conflictCopy: true },
    } as never);
    dispatchEvent(new Event('offline'));
    room.replace(file);

    // Act
    dispatchEvent(new Event('online'));
    letIn();
    await vi.waitFor(() => expect(store).toHaveBeenCalled());
    await vi.waitFor(() => expect(FakeSocket.all).toHaveLength(3));
    letIn();

    // Assert
    await vi.waitFor(() => expect(live.shown).toBe(true));
    expect(store.mock.calls[0]?.[1]).toMatchObject({ name: 'book.xlsx', baseRevision: REVISION });
    expect([live.copied, await input(0, 0)]).toEqual([true, '']);
    // What was stored is a workbook with the edit in it.
    const stored = new Uint8Array(await (store.mock.calls[0]?.[0] as Blob).arrayBuffer());
    room.replace(stored);
    dispatchEvent(new Event('offline'));
    dispatchEvent(new Event('online'));
    room.id = '0190aaaa-0000-7000-8000-0000000000a3';
    letIn();
    await vi.waitFor(async () => expect(await input(0, 0)).toBe('left over'));
  });
});

describe('what a person has in front of them', () => {
  it('stays on its cell, with what is being typed, when somebody puts rows in above', async () => {
    // Arrange
    const desk = await opened();
    await live.edit(live.version, typed(9, 0, 'below'));
    await vi.waitFor(() => expect(live.waiting).toBe(0));
    desk.select(4, 1);
    await desk.startDraft('cell', 'mine');

    // Act
    room.edit(rowsIn(0, 2));
    await vi.waitFor(() => expect(desk.active).toEqual({ row: 6, col: 1 }));
    await desk.commit();

    // Assert
    expect(await input(6, 1)).toBe('mine');
  });

  it('takes an edit made before the page has seen a change to the cell the person saw', async () => {
    // Arrange
    const desk = await opened();
    await live.edit(live.version, typed(9, 0, 'below'));
    await vi.waitFor(() => expect(live.waiting).toBe(0));
    desk.select(4, 1);
    await desk.startDraft('cell', 'mine');

    // Act
    room.edit(rowsIn(0));
    const made = desk.commit();

    // Assert
    expect(await made).toBe(true);
    await vi.waitFor(async () => expect(await input(5, 1)).toBe('mine'));
  });

  it('puts what is typed right after Enter into the next cell', async () => {
    // Arrange
    const desk = await opened();

    // Act
    await desk.startDraft('cell', 'one');
    const first = desk.commit();
    const step = desk.step('Down');
    await desk.startDraft('cell', 'two');
    await Promise.all([first, step, desk.commit()]);

    // Assert
    expect([await input(0, 0), await input(1, 0)]).toEqual(['one', 'two']);
  });

  it('adds letters typed while the text of the cell is on its way to that text', async () => {
    // Arrange
    const desk = await opened();
    await live.edit(live.version, typed(3, 0, 'Total'));

    // Act
    desk.select(3, 0);
    const started = desk.startDraft('cell');
    void desk.startDraft('cell', '!');
    await started;

    // Assert
    expect(desk.draft).toMatchObject({ text: 'Total!', was: 'Total' });
  });

  it('gives a refused text back in its cell', async () => {
    // Arrange
    const desk = await opened();
    vi.spyOn(live, 'edit').mockImplementation(() => {
      live.problem = { why: 'impossible', reason: 'no' };
      return Promise.resolve(false);
    });

    // Act
    await desk.startDraft('cell', 'wrong');
    const made = desk.commit();
    void desk.step('Down');
    await made;

    // Assert
    expect([desk.active, desk.draft?.text]).toEqual([{ row: 0, col: 0 }, 'wrong']);
  });

  it('moves a copied formula along, but not a cut one', async () => {
    // Arrange
    const desk = await opened();
    await live.edit(live.version, typed(0, 0, '=B1'));

    // Act
    const text = await desk.copy(false);
    await desk.empty();
    desk.select(2, 0);
    await desk.paste(text);
    desk.select(0, 0);
    const cut = await desk.copy(true);
    const untilTheClipboardHasIt = await input(0, 0);
    await desk.empty();
    desk.select(4, 0);
    await desk.paste(cut);

    // Assert
    expect(untilTheClipboardHasIt).toBe('=B1');
    expect([await input(0, 0), await input(2, 0), await input(4, 0)]).toEqual(['', '=B3', '=B1']);
  });

  it('goes to another sheet when somebody deletes the one it was on', async () => {
    // Arrange
    const desk = await opened();
    await desk.addSheet();
    const before = desk.sheet;
    await vi.waitFor(() => expect(live.waiting).toBe(0));

    // Act
    room.edit({ type: 'removeSheet', index: 1 });

    // Assert
    expect(before).toBe(1);
    await vi.waitFor(() => expect(desk.sheet).toBe(0));
  });

  it('stays on its cell when several changes of others arrive close together', async () => {
    // Arrange
    const desk = await opened();
    await live.edit(live.version, typed(9, 0, 'below'));
    await vi.waitFor(() => expect(live.waiting).toBe(0));
    desk.select(5, 0);

    // Act
    for (let time = 0; time < 3; time += 1) room.edit(rowsIn(0));

    // Assert
    await vi.waitFor(async () => expect(await input(12, 0)).toBe('below'));
    await vi.waitFor(() => expect(desk.active).toEqual({ row: 8, col: 0 }));
  });

  it('puts what is typed in any part of a merged cell into the cell that shows it', async () => {
    // Arrange
    const desk = await opened();
    const area = { row: 0, col: 0, toRow: 1, toCol: 1 };
    const merge = async (merged: boolean) => {
      const { version } = live;
      room.edit({ type: 'merge', sheet: 0, area, merged });
      await vi.waitFor(() => expect(live.version).toBeGreaterThan(version));
    };
    await merge(true);

    // Act
    desk.select(1, 1);
    await desk.startDraft('cell', 'whole');
    await desk.commit();
    await vi.waitFor(() => expect(live.waiting).toBe(0));
    await merge(false);

    // Assert
    expect([await input(0, 0), await input(1, 1)]).toEqual(['whole', '']);
  });

  it('keeps the menu of a sheet on that sheet when somebody adds one before it', async () => {
    // Arrange
    const desk = await opened();
    await desk.addSheet();
    const { name } = live.tabs[1] ?? {};
    await vi.waitFor(() => expect(live.waiting).toBe(0));
    desk.marked = 1;

    // Act
    room.edit({ type: 'addSheet', index: 0, name: 'New' });
    await vi.waitFor(() => expect(desk.marked).toBe(2));

    // Assert
    expect(live.tabs[desk.marked]?.name).toBe(name);
  });

  it('is not saved while something is being typed, and settles by entering that', async () => {
    // Arrange
    const desk = await opened();
    await desk.startDraft('cell', 'half');
    const before = live.drafting;

    // Act
    const settled = live.settle();
    const during = live.waiting;
    await settled;

    // Assert
    expect([before, during, live.drafting, await input(0, 0)]).toEqual([true, 1, false, 'half']);
  });

  it('is told what was being typed when the workbook had to be loaded again', async () => {
    // Arrange
    const desk = await opened();
    await desk.startDraft('cell', 'half');

    // Act
    room.replace(file);
    dispatchEvent(new Event('offline'));
    dispatchEvent(new Event('online'));
    letIn();

    // Assert
    await vi.waitFor(() => expect(live.problem).toEqual({ why: 'typed', text: 'half' }));
  });

  it('undoes what was typed a moment ago, and stays where the person went during a paste', async () => {
    // Arrange
    const desk = await opened();
    await live.edit(live.version, typed(3, 0, 'first'));

    // Act
    const pasted = desk.paste('a\tb');
    live.undo();
    desk.select(9, 9);
    await pasted;

    // Assert
    await vi.waitFor(async () => expect(await input(0, 0)).toBe(''));
    expect([await input(3, 0), desk.active]).toEqual(['first', { row: 9, col: 9 }]);
  });
});
