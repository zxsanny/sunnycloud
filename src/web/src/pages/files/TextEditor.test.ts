import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { EditorView } from '@codemirror/view';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeSocket } from '../../../tests/support/fakeSocket';
import { LiveRoom, told } from '../../../tests/support/liveRoom';
import { TreeServer } from '../../../tests/support/treeServer';
import { App } from '../../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate, route, startRouter } from '$lib/router';
import { session } from '$lib/session';
import TextEditor from './TextEditor.svelte';

let server: TreeServer;
let room: LiveRoom;

const textFile = (name: string) =>
  server.add(server.root, { name, kind: 'file', size: 5, media_type: null });

class RoomSocket extends FakeSocket {
  override send(data: Uint8Array) {
    super.send(data);
    room.receive(data);
  }
}

/** The editor inside its shadow root. */
function editor(): EditorView {
  for (const host of document.querySelectorAll('*')) {
    const content = host.shadowRoot?.querySelector<HTMLElement>('.cm-editor');
    const view = content && EditorView.findFromDOM(content);
    if (view) return view;
  }
  throw new Error('no editor is open');
}
const type = (what: string) => {
  const view = editor();
  view.dispatch({ changes: { from: view.state.doc.length, insert: what } });
  flushSync();
};

/** The dialog with the room's text in it. */
async function opened(onclose = vi.fn(), name = 'notes.txt', letIn = true) {
  render(TextEditor, { node: textFile(name), onclose, socket: (url) => new RoomSocket(url) });
  // The first text loads the editor's code, which takes over a second on a busy CI runner.
  await vi.waitFor(() => FakeSocket.last, { timeout: 15_000 });
  FakeSocket.last.open();
  if (letIn) room.greet();
  flushSync();
  return onclose;
}

beforeEach(() => {
  server = new TreeServer();
  FakeSocket.reset();
  room = new LiveRoom('hello', (frame) => FakeSocket.last.deliver(frame));
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  session.status = 'idle';
  session.account = null;
  folderStore.thumbs = {};
  localStorage.clear();
  viewPreference.mode = 'list';
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('the text editor', () => {
  it.each(['notes.txt', 'page.html', 'app.js'])('opens %s from the list', async (name) => {
    // Arrange
    textFile(name);
    vi.stubGlobal('WebSocket', RoomSocket);
    navigate('/', { replace: true });
    render(App);
    const user = userEvent.setup();

    // Act
    await user.dblClick(await screen.findByRole('row', { name }));

    // Assert
    expect(await screen.findByRole('dialog', { name })).toBeInTheDocument();
    await vi.waitFor(
      () => expect(FakeSocket.all.some(({ url }) => url.endsWith('/live'))).toBe(true),
      { timeout: 15_000 },
    );
  });

  it('sends what is typed and says when the file has it', async () => {
    // Arrange
    await opened();

    // Act
    type('!');
    const before = screen.getByRole('status').textContent;
    FakeSocket.last.deliver(told.saved('0190aaaa-0000-7000-8000-00000000f004'));
    flushSync();

    // Assert
    expect(room.text).toBe('hello!');
    expect(before).toBe('Saving.');
    expect(screen.getByRole('status')).toHaveTextContent('All changes are saved.');
  });

  it('asks for a save now with Ctrl+S', async () => {
    // Arrange
    await opened();
    const user = userEvent.setup();

    // Act
    await user.keyboard('{Control>}s{/Control}');

    // Assert
    expect(room.saves).toBe(1);
  });

  it('shows the others with their names and cursors', async () => {
    // Arrange
    await opened();
    const { encodeSelection } = await import('$lib/live/cursors');

    // Act
    FakeSocket.last.deliver(told.person(2, 'Olena'));
    FakeSocket.last.deliver(told.cursorOf(2, encodeSelection(room.doc.getText('text'), 0, 4)));
    flushSync();

    // Assert
    expect(screen.getByText('Also here: Olena')).toBeInTheDocument();
    expect(editor().dom.querySelector('.cm-person-name')).toHaveTextContent('Olena');
    expect(editor().dom.querySelector('.cm-picked')).toHaveTextContent('hell');
  });

  it('undoes only what was typed here', async () => {
    // Arrange
    await opened();
    type(' mine');
    room.edit((text) => text.insert(0, 'theirs '));

    // Act
    editor().contentDOM.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true }),
    );

    // Assert
    expect(room.text).toBe('theirs hello');
  });

  it('lets a viewer read and copy, not change', async () => {
    // Arrange
    room.mayEdit = false;

    // Act
    await opened();
    const reading = editor().state.readOnly;
    FakeSocket.last.deliver(told.rights(true));
    flushSync();

    // Assert
    expect([reading, editor().state.readOnly]).toEqual([true, false]);
  });

  it('says that the connection is gone and that the typed text is kept', async () => {
    // Arrange
    await opened();

    // Act
    FakeSocket.last.serverClose(1006);
    type('!');

    // Assert
    expect(screen.getByRole('status')).toHaveTextContent(/^Offline. Your changes are kept/);
    expect(editor().state.doc.toString()).toBe('hello!');
  });

  it('says why the file cannot be saved', async () => {
    // Arrange
    await opened();

    // Act
    FakeSocket.last.deliver(told.saveFailed(1));
    flushSync();

    // Assert
    expect(screen.getByRole('alert')).toHaveTextContent('There is no space left.');
  });

  it('asks before closing over changes that the server does not have', async () => {
    // Arrange
    room.confirms = false;
    const onclose = await opened();
    const user = userEvent.setup();
    type('!');

    // Act
    await user.keyboard('{Escape}');
    const askedOnEscape = onclose.mock.calls.length;
    await user.click(screen.getByRole('button', { name: 'Keep editing' }));
    await user.click(screen.getByRole('button', { name: 'Close' }));
    await user.click(screen.getByRole('button', { name: 'Discard changes' }));

    // Assert
    expect(askedOnEscape).toBe(0);
    expect(onclose).toHaveBeenCalledOnce();
  });

  it('holds the Back button while the server does not have the changes', async () => {
    // Arrange
    room.confirms = false;
    navigate('/', { replace: true });
    const stop = startRouter();
    await opened();
    type('!');

    // Act: the browser moves back, then tells the app
    history.replaceState(null, '', '/account');
    dispatchEvent(new PopStateEvent('popstate'));

    // Assert
    expect(await screen.findByText(/have not reached the server/)).toBeInTheDocument();
    expect(route.path).toBe('/');
    expect(location.pathname).toBe('/');
    stop();
  });

  it('asks the browser to warn before the tab closes only over unsent changes', async () => {
    // Arrange
    room.confirms = false;
    await opened();
    const leaving = () => {
      const event = new Event('beforeunload', { cancelable: true });
      dispatchEvent(event);
      return event.defaultPrevented;
    };

    // Act
    const unchanged = leaving();
    type('!');
    const changed = leaving();

    // Assert
    expect([unchanged, changed]).toEqual([false, true]);
  });

  it('closes at once when the server has everything', async () => {
    // Arrange
    const onclose = await opened();
    const user = userEvent.setup();
    type('!');

    // Act
    await user.click(screen.getByRole('button', { name: 'Close' }));

    // Assert
    expect(onclose).toHaveBeenCalledOnce();
  });

  it('offers the download of a file that is not text', async () => {
    // Arrange
    await opened(vi.fn(), 'data.txt', false);

    // Act
    FakeSocket.last.serverClose(4415);
    flushSync();

    // Assert
    expect(screen.getByText(/not plain text/)).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Download' })).toHaveAttribute('download', 'data.txt');
  });
});
