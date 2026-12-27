import { createYrsSession } from '@betteroffice/docx/yrs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { blankDocx, blankXlsx } from '../../../pages/files/blankOffice';
import { engineHere } from '../../../../tests/support/excel';
import { roomEngineHere } from '../../../../tests/support/room';
import type { NodeView } from '$lib/api';
import { LiveSheet } from '../sheet/liveSheet.svelte';
import { SheetContents, WordContents } from './contents';
import { RoomEngine } from './engine';
import { Room, type RoomOptions, type Stored } from './room';

const REVISION = '0190aaaa-0000-7000-8000-00000000f002';
const NEXT = '0190aaaa-0000-7000-8000-00000000f003';
const LAST = '0190aaaa-0000-7000-8000-00000000f004';
const node = {
  node_id: 'n1',
  parent_id: 'p1',
  name: 'book.xlsx',
  current_revision: REVISION,
} as NodeView;

const bytesOf = async (blob: Promise<Blob>) => new Uint8Array(await (await blob).arrayBuffer());
const store = vi.fn<RoomOptions['store']>();
const stored = (revisionId: string, conflictCopy = false): Stored => ({
  ok: true,
  revisionId,
  conflictCopy,
});
const ended: (() => void)[] = [];

function roomOf(original: Uint8Array, more: Partial<RoomOptions> = {}): Room {
  const contents = new SheetContents(original, new RoomEngine(roomEngineHere));
  const room = new Room({
    ...{ contents, original, revisionId: REVISION, mayEdit: true, store },
    ...more,
  });
  ended.push(() => room.end());
  return room;
}

/** The editor's side, as the page has it. */
async function editorIn(room: Room): Promise<LiveSheet> {
  const live = new LiveSheet({
    node,
    shareId: null,
    store: () => Promise.reject(new Error('the editor stores nothing itself')),
    checkSession: () => Promise.resolve(),
    socket: room.enter,
    worker: engineHere,
  });
  ended.push(() => live.close());
  // A connection that was refused comes back after a pause.
  await vi.waitFor(() => expect(live.shown).toBe(true), 10_000);
  return live;
}

async function type(live: LiveSheet, row: number, input: string) {
  await live.edit(live.version, { type: 'cells', sheet: 0, cells: [{ row, col: 0, input }] });
  await vi.waitFor(() => expect(live.waiting).toBe(0));
}
const cell = async (live: LiveSheet, row: number) => {
  const look = await live.ask('look', 0, row, 0, { row, col: 0, toRow: row, toCol: 0 });
  return look.input;
};

let original: Uint8Array;
beforeEach(async () => {
  store.mockReset();
  original = await bytesOf(blankXlsx());
});
afterEach(() => {
  for (const end of ended.splice(0)) end();
});

describe('a workbook whose room is on the page', () => {
  it('stores the whole file with the edit, on the revision it was read from', async () => {
    // Arrange
    store.mockResolvedValue(stored(NEXT));
    const live = await editorIn(roomOf(original));

    // Act
    await type(live, 0, 'kept');
    const before = live.unsaved;
    live.save();

    // Assert
    await vi.waitFor(() => expect(live.unsaved).toBe(false));
    expect(before).toBe(true);
    expect(store.mock.calls.map(([, base]) => base)).toEqual([REVISION]);
    const again = await editorIn(roomOf(store.mock.calls[0]?.[0] as Uint8Array));
    expect(await cell(again, 0)).toBe('kept');
  });

  it('saves by itself after a quiet moment, and the next save stands on the one before', async () => {
    // Arrange
    store.mockResolvedValueOnce(stored(NEXT)).mockResolvedValueOnce(stored(LAST));
    const live = await editorIn(roomOf(original, { times: { quiet: 20 } }));

    // Act
    await type(live, 0, 'one');
    await vi.waitFor(() => expect(store).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => expect(live.unsaved).toBe(false));
    await type(live, 1, 'two');

    // Assert
    await vi.waitFor(() => expect(store).toHaveBeenCalledTimes(2));
    expect(store.mock.calls.map(([, base]) => base)).toEqual([REVISION, NEXT]);
  });

  it('keeps the edits and tries again when they could not be stored', async () => {
    // Arrange
    store.mockResolvedValueOnce({ ok: false, trouble: 'NoSpace' });
    store.mockResolvedValueOnce(stored(NEXT));
    const live = await editorIn(roomOf(original, { times: { retry: 300 } }));

    // Act
    await type(live, 0, 'kept');
    live.save();

    // Assert
    await vi.waitFor(() => expect(live.trouble).toBe('NoSpace'));
    expect(live.unsaved).toBe(true);
    expect(await cell(live, 0)).toBe('kept');
    await vi.waitFor(() => expect(live.unsaved).toBe(false));
    expect(store).toHaveBeenCalledTimes(2);
  });

  it('gives an editor that comes back everything, also what is not stored', async () => {
    // Arrange
    const room = roomOf(original);
    const first = await editorIn(room);
    await type(first, 0, 'before');
    first.close();

    // Act
    const second = await editorIn(room);

    // Assert
    expect(await cell(second, 0)).toBe('before');
    expect(store).not.toHaveBeenCalled();
  });

  it('gives the file with edits that are not stored, for a download', async () => {
    // Arrange
    const room = roomOf(original);
    await type(await editorIn(room), 0, 'mine');

    // Act
    const file = await room.file();

    // Assert
    expect(file.current).toBe(true);
    expect(await cell(await editorIn(roomOf(file.content)), 0)).toBe('mine');
  });

  it('says that edits are not stored also while no editor is connected', async () => {
    // Arrange
    store.mockResolvedValue(stored(NEXT));
    const said: boolean[] = [];
    const room = roomOf(original, { onunsaved: (unsaved) => said.push(unsaved) });
    const live = await editorIn(room);
    await type(live, 0, 'mine');
    live.close();
    const before = said.at(-1);

    // Act
    room.save();

    // Assert
    expect(before).toBe(true);
    await vi.waitFor(() => expect(said.at(-1)).toBe(false));
  });

  it('keeps a save that was asked for before the edit had arrived', async () => {
    // Arrange
    store.mockResolvedValue(stored(NEXT));
    const live = await editorIn(roomOf(original));

    // Act
    live.save();
    await type(live, 0, 'late');

    // Assert
    await vi.waitFor(() => expect(store).toHaveBeenCalledTimes(1));
  });

  it('tells the store to stop when the changes are discarded', async () => {
    // Arrange
    store.mockReturnValue(new Promise(() => undefined));
    const room = roomOf(original);
    const live = await editorIn(room);
    await type(live, 0, 'discarded');
    live.save();
    await vi.waitFor(() => expect(store).toHaveBeenCalled());

    // Act
    room.end();

    // Assert
    expect(store.mock.calls[0]?.[2].aborted).toBe(true);
  });

  it('tells an editor that was away of the conflict copy made meanwhile', async () => {
    // Arrange
    store.mockResolvedValue(stored(NEXT, true));
    const said: boolean[] = [];
    const room = roomOf(original, { onunsaved: (unsaved) => said.push(unsaved) });
    const first = await editorIn(room);
    await type(first, 0, 'mine');
    first.close();
    room.save();
    await vi.waitFor(() => expect(said.at(-1)).toBe(false));

    // Act
    const second = await editorIn(room);

    // Assert
    await vi.waitFor(() => expect(second.copied).toBe(true));
  });

  it('starts the engine again when it did not load', async () => {
    // Arrange
    let starts = 0;
    const engine = new RoomEngine(() => {
      starts += 1;
      const worker = roomEngineHere();
      if (starts === 1) worker.postMessage = () => worker.onerror?.(new Event('error'));
      return worker;
    });
    const room = roomOf(original, { contents: new SheetContents(original, engine) });

    // Act
    const live = await editorIn(room);

    // Assert
    expect(live.ended).toBeNull();
    expect(starts).toBe(2);
  });

  it('takes no edit from a person who may only look', async () => {
    // Arrange
    const live = await editorIn(roomOf(original, { mayEdit: false, times: { quiet: 0 } }));

    // Act
    await live.edit(live.version, {
      type: 'cells',
      sheet: 0,
      cells: [{ row: 0, col: 0, input: 'x' }],
    });
    await new Promise((resolve) => setTimeout(resolve, 100));

    // Assert
    expect(live.mayEdit).toBe(false);
    expect(store).not.toHaveBeenCalled();
  });
});

describe('a Word document whose room is on the page', () => {
  it('writes a file that has the edit', async () => {
    // Arrange
    const file = await bytesOf(blankDocx());
    const contents = new WordContents(file, new RoomEngine(roomEngineHere));
    ended.push(() => contents.close());
    await contents.open();
    const state = contents.state(new Uint8Array());
    const length = new DataView(state.buffer).getUint32(0, true);
    const session = await createYrsSession();
    session.openDocx(state.slice(4, 4 + length), false);
    session.loadState(state.slice(8 + length));
    const updates: Uint8Array[] = [];
    session.onUpdate((update) => updates.push(update));
    const paraId = session.paragraphs('body')[0]?.paraId ?? '';

    // Act
    session.insertText({ story: 'body', paraId, offset: 0 }, 'our plan');
    for (const update of updates) await contents.edit(update);
    const saved = await contents.file();

    // Assert
    const again = await createYrsSession();
    again.openDocx(saved, true);
    expect(again.paragraphs('body').map(({ text }) => text)).toEqual(['our plan']);
  });
});
