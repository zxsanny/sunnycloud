import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import * as Y from 'yjs';
import { FakeSocket } from '../../../tests/support/fakeSocket';
import { LiveRoom, NEXT_ROOM, told } from '../../../tests/support/liveRoom';
import type { NodeView } from '$lib/api';
import type { SaveResult, SaveTarget } from '$lib/transfer';
import { decodeSelection, encodeSelection } from './cursors';
import { LiveFile } from './liveFile.svelte';

const REVISION = '0190aaaa-0000-7000-8000-00000000f002';
const SAVED = '0190aaaa-0000-7000-8000-00000000f003';
const node = {
  node_id: 'n1',
  parent_id: 'p1',
  name: 'notes.txt',
  current_revision: REVISION,
} as NodeView;

let room: LiveRoom;
let live: LiveFile;
const store = vi.fn<(content: Blob, target: SaveTarget) => Promise<SaveResult>>();
const checkSession = vi.fn(() => Promise.resolve());

class RoomSocket extends FakeSocket {
  override send(data: Uint8Array) {
    super.send(data);
    room.receive(data);
  }
}

/** The network lets the newest socket through to the room. */
function letIn() {
  FakeSocket.last.open();
  room.greet();
}
const type = (at: number, what: string) => live.text?.insert(at, what);
const drop = (code = 1006) => FakeSocket.last.serverClose(code);

beforeEach(() => {
  vi.useFakeTimers();
  FakeSocket.reset();
  store.mockReset();
  checkSession.mockClear();
  room = new LiveRoom('hello', (frame) => FakeSocket.last.deliver(frame));
  live = new LiveFile({
    node,
    shareId: null,
    store,
    checkSession,
    socket: (url) => new RoomSocket(url),
  });
});
afterEach(() => {
  live.close();
  vi.useRealTimers();
});

describe('a file that several people edit', () => {
  it('shows the room text and sends what is typed until the server has it', () => {
    // Arrange
    room.confirms = false;
    letIn();

    // Act
    type(5, '!');
    const before = live.waiting;
    FakeSocket.last.deliver(told.confirmed(1));

    // Assert
    expect(room.text).toBe('hello!');
    expect([before, live.waiting, live.unsaved]).toEqual([1, 0, true]);
  });

  it('takes in an edit of somebody else without sending it back', () => {
    // Arrange
    letIn();

    // Act
    room.edit((text) => text.insert(0, 'oh, '));

    // Assert
    expect(live.text?.toString()).toBe('oh, hello');
    expect(room.edits).toEqual([]);
  });

  it('merges what was typed offline with what the others typed meanwhile', () => {
    // Arrange
    letIn();
    drop();

    // Act
    type(5, ' world');
    const offline = { online: live.online, waiting: live.waiting };
    room.doc.getText('text').insert(0, 'oh, ');
    vi.advanceTimersByTime(2_000);
    letIn();

    // Assert
    expect(offline).toEqual({ online: false, waiting: 1 });
    expect(room.text).toBe('oh, hello world');
    expect(live.text?.toString()).toBe('oh, hello world');
    expect(live.waiting).toBe(0);
  });

  it('sends an edit again whose answer was lost, and it counts once', () => {
    // Arrange
    room.confirms = false;
    letIn();
    type(5, '!');
    drop();

    // Act
    room.confirms = true;
    vi.advanceTimersByTime(2_000);
    letIn();

    // Assert
    expect(room.text).toBe('hello!');
    expect(live.waiting).toBe(0);
  });

  it('stores edits of an ended room as a version of the file and opens the new room', async () => {
    // Arrange
    room.form = 3;
    letIn();
    FakeSocket.last.deliver(told.saved(SAVED));
    drop();
    type(5, '\nmine');
    room.replace('theirs');
    store.mockResolvedValue({
      ok: true,
      value: { nodeId: 'n1', revisionId: REVISION, conflictCopy: true },
    });

    // Act
    vi.advanceTimersByTime(2_000);
    letIn();
    await vi.advanceTimersByTimeAsync(0);
    letIn();

    // Assert
    const [content, target] = store.mock.calls[0] ?? [];
    expect([...new Uint8Array((await content?.arrayBuffer()) ?? new ArrayBuffer(0))]).toEqual([
      ...new TextEncoder().encode('\uFEFFhello\r\nmine'),
    ]);
    expect(target).toEqual({
      shareId: null,
      parentId: 'p1',
      name: 'notes.txt',
      baseRevision: SAVED,
    });
    expect(room.id).toBe(NEXT_ROOM);
    expect(room.text).toBe('theirs');
    expect(live.text?.toString()).toBe('theirs');
    expect([live.copied, live.waiting]).toEqual([true, 0]);
  });

  it('keeps the text on the page when edits of an ended room cannot be stored', async () => {
    // Arrange
    letIn();
    drop();
    type(5, '!');
    room.replace('theirs');
    store.mockResolvedValue({ ok: false, error: { code: 'Network', text: '' } });

    // Act
    vi.advanceTimersByTime(2_000);
    letIn();
    await vi.advanceTimersByTimeAsync(0);

    // Assert
    expect(live.ended).toBe('NotStored');
    expect(live.text?.toString()).toBe('hello!');
    expect([live.mayEdit, live.waiting]).toEqual([false, 1]);
  });

  it('starts from the room text when its edit made the file too large', () => {
    // Arrange
    letIn();
    room.confirms = false;
    type(5, 'x');
    room.replace('hello');

    // Act
    drop(4413);
    vi.advanceTimersByTime(2_000);
    letIn();

    // Assert
    expect(live.text?.toString()).toBe('hello');
    expect(live.takenBack).toEqual({ why: 'TooLarge', text: 'hellox' });
    expect(live.waiting).toBe(0);
    expect(store).not.toHaveBeenCalled();
  });

  it('takes back a paste that the server would not even read', async () => {
    // Arrange
    letIn();

    // Act
    type(0, 'x'.repeat(3 << 20));
    await Promise.resolve();
    vi.advanceTimersByTime(2_000);
    letIn();

    // Assert
    expect(room.edits).toHaveLength(0);
    expect(live.text?.toString()).toBe('hello');
    expect(live.takenBack).toMatchObject({ why: 'TooLarge' });
  });

  it('takes back what was on its way when the right to edit ended, and can edit again later', () => {
    // Arrange
    letIn();
    room.confirms = false;
    type(5, ' refused');
    room.replace('hello');

    // Act
    FakeSocket.last.deliver(told.rights(false));
    room.confirms = true;
    vi.advanceTimersByTime(2_000);
    letIn();
    type(0, 'x');

    // Assert
    expect(live.takenBack).toEqual({ why: 'ReadOnly', text: 'hello refused' });
    expect([room.text, live.waiting]).toEqual(['xhello', 0]);
  });

  it('says that everything is saved when the save came while it was away', () => {
    // Arrange
    letIn();
    type(5, '!');
    const before = live.unsaved;

    // Act
    drop();
    room.saved = SAVED;
    vi.advanceTimersByTime(2_000);
    letIn();

    // Assert
    expect([before, live.unsaved]).toEqual([true, false]);
  });

  it.each([
    [4404, 'Gone'],
    [4415, 'NotText'],
    [4503, 'Full'],
    [1002, 'Failed'],
  ])('ends for good on close code %i', (code, why) => {
    // Act
    drop(code);
    vi.advanceTimersByTime(60_000);

    // Assert
    expect(live.ended).toBe(why);
    expect(FakeSocket.all).toHaveLength(1);
  });

  it('checks the session once when the socket is refused again and again', () => {
    // Act
    for (let refused = 0; refused < 5; refused += 1) {
      drop();
      vi.advanceTimersByTime(40_000);
    }

    // Assert
    expect(live.unreachable).toBe(true);
    expect(checkSession).toHaveBeenCalledOnce();
  });

  it('leaves a socket that does not answer a ping', () => {
    // Arrange
    letIn();
    room.receive = () => undefined;

    // Act
    vi.advanceTimersByTime(41_000);

    // Assert
    expect(live.online).toBe(false);
  });
});

describe('the place of a cursor', () => {
  it('moves with an edit before it', () => {
    // Arrange
    const text = new Y.Doc().getText('text');
    text.insert(0, 'hello world');
    const cursor = encodeSelection(text, 6, 11);

    // Act
    text.insert(0, '>> ');

    // Assert
    expect(decodeSelection(text, cursor)).toEqual({ anchor: 9, head: 14 });
    expect(cursor.length).toBeLessThanOrEqual(256);
  });

  it('is nothing when the bytes are no place', () => {
    // Arrange
    vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    const text = new Y.Doc().getText('text');

    // Act
    const places = [[], [0], [3, 255], [1, 255, 255, 255]].map((bytes) =>
      decodeSelection(text, Uint8Array.from(bytes)),
    );

    // Assert
    expect(places).toEqual([null, null, null, null]);
  });
});
