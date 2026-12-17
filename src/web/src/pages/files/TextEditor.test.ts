import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TreeServer } from '../../../tests/support/treeServer';
import { App } from '../../app';
import { folderStore, viewPreference } from '$lib/files';
import { navigate, route, startRouter } from '$lib/router';
import { session } from '$lib/session';
import { transfer } from '$lib/transfer';
import TextEditor from './TextEditor.svelte';

const REVISION = '0190aaaa-0000-7000-8000-00000000f002';
const NEXT = '0190aaaa-0000-7000-8000-00000000f004';

let server: TreeServer;

/** A text file whose current revision holds `content`, served by the revision content route. */
function textFile(name: string, content: Uint8Array<ArrayBuffer> | string, size?: number) {
  const bytes = typeof content === 'string' ? new TextEncoder().encode(content) : content;
  const node = server.add(server.root, {
    name,
    kind: 'file',
    size: size ?? bytes.length,
    current_revision: REVISION,
    media_type: null,
  });
  server.intercept = (_method, path) =>
    path === `/api/v1/revisions/${REVISION}/content`
      ? new Response(bytes, { status: 206 })
      : undefined;
  return node;
}

const saved = (conflictCopy = false, nodeId = '') =>
  vi.spyOn(transfer, 'saveFile').mockResolvedValue({
    ok: true,
    value: { nodeId, revisionId: NEXT, conflictCopy },
  });

const textbox = () => screen.findByRole('textbox') as Promise<HTMLTextAreaElement>;
const saveButton = () => screen.getByRole('button', { name: 'Save' });

beforeEach(() => {
  server = new TreeServer();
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
  it('opens a text file from the list instead of downloading it', async () => {
    // Arrange
    textFile('notes.txt', 'hello\n');
    navigate('/', { replace: true });
    render(App);
    const user = userEvent.setup();

    // Act
    await user.click(await screen.findByRole('button', { name: 'notes.txt' }));

    // Assert
    expect(await textbox()).toHaveValue('hello\n');
    expect(screen.getByRole('dialog', { name: 'notes.txt' })).toBeInTheDocument();
    expect(saveButton()).toBeDisabled();
  });

  it('saves an edit on the opened revision, keeping CRLF and the byte-order mark', async () => {
    // Arrange
    const node = textFile('notes.txt', '\uFEFFone\r\n');
    const saveFile = saved();
    render(TextEditor, { node, onclose: () => {} });
    const user = userEvent.setup();

    // Act
    await user.type(await textbox(), 'two\n', { initialSelectionStart: 4 });
    await user.click(saveButton());
    await screen.findByText('No unsaved changes');

    // Assert
    const [content, target] = saveFile.mock.calls[0] ?? [];
    const written = new Uint8Array((await content?.arrayBuffer()) ?? new ArrayBuffer(0));
    expect([...written]).toEqual([...new TextEncoder().encode('\uFEFFone\r\ntwo\r\n')]);
    expect(target).toEqual({
      shareId: null,
      parentId: server.root.node_id,
      name: 'notes.txt',
      baseRevision: REVISION,
    });
  });

  it('saves with Ctrl+S and builds the next save on the new revision', async () => {
    // Arrange
    const node = textFile('app.log', 'a');
    const saveFile = saved();
    render(TextEditor, { node, onclose: () => {} });
    const user = userEvent.setup();

    // Act
    await user.type(await textbox(), 'b');
    await user.keyboard('{Control>}s{/Control}');
    await screen.findByText('No unsaved changes');
    await user.type(await textbox(), 'c');
    await user.keyboard('{Control>}s{/Control}');

    // Assert
    await waitFor(() => expect(saveFile).toHaveBeenCalledTimes(2));
    expect(saveFile.mock.calls[1]?.[1].baseRevision).toBe(NEXT);
  });

  it('says when the file had changed elsewhere', async () => {
    // Arrange
    const node = textFile('notes.txt', 'mine');
    saved(true, node.node_id);
    render(TextEditor, { node, onclose: () => {} });
    const user = userEvent.setup();

    // Act
    await user.type(await textbox(), '!');
    await user.click(saveButton());

    // Assert
    expect(await screen.findByText(/changed elsewhere/)).toBeInTheDocument();
  });

  it('keeps the text and shows why when a save fails', async () => {
    // Arrange
    const node = textFile('notes.txt', 'mine');
    vi.spyOn(transfer, 'saveFile').mockResolvedValue({
      ok: false,
      error: { code: 'Network', text: 'The connection was lost.' },
    });
    render(TextEditor, { node, onclose: () => {} });
    const user = userEvent.setup();

    // Act
    await user.type(await textbox(), '!');
    await user.click(saveButton());

    // Assert
    expect(await screen.findByRole('alert')).toHaveTextContent('The connection was lost.');
    expect(await textbox()).toHaveValue('mine!');
    expect(saveButton()).toBeEnabled();
  });

  it('asks before closing over unsaved changes', async () => {
    // Arrange
    const node = textFile('notes.txt', 'mine');
    const onclose = vi.fn();
    render(TextEditor, { node, onclose });
    const user = userEvent.setup();
    await user.type(await textbox(), '!');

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

  it('holds the Back button while there are unsaved changes', async () => {
    // Arrange
    const node = textFile('notes.txt', 'mine');
    navigate('/', { replace: true });
    const stop = startRouter();
    render(TextEditor, { node, onclose: () => {} });
    const user = userEvent.setup();
    await user.type(await textbox(), '!');

    // Act: the browser moves back, then tells the app
    history.replaceState(null, '', '/account');
    dispatchEvent(new PopStateEvent('popstate'));

    // Assert
    expect(await screen.findByText('Your changes are not saved.')).toBeInTheDocument();
    expect(route.path).toBe('/');
    expect(location.pathname).toBe('/');
    stop();
  });

  it('asks the browser to warn before the tab closes only while there are unsaved changes', async () => {
    // Arrange
    const node = textFile('notes.txt', 'mine');
    render(TextEditor, { node, onclose: () => {} });
    const user = userEvent.setup();
    const box = await textbox();
    const leaving = () => {
      const event = new Event('beforeunload', { cancelable: true });
      dispatchEvent(event);
      return event.defaultPrevented;
    };

    // Act
    const unchanged = leaving();
    await user.type(box, '!');
    const changed = leaving();

    // Assert
    expect([unchanged, changed]).toEqual([false, true]);
  });

  it('closes at once when nothing was changed', async () => {
    // Arrange
    const node = textFile('notes.txt', '');
    const onclose = vi.fn();
    render(TextEditor, { node, onclose });
    const user = userEvent.setup();
    await textbox();

    // Act
    await user.click(screen.getByRole('button', { name: 'Close' }));

    // Assert
    expect(onclose).toHaveBeenCalledOnce();
  });

  it('does not read a file above 2 MiB and offers the download', async () => {
    // Arrange
    const node = textFile('app.log', 'x', 3 * 1024 * 1024);

    // Act
    render(TextEditor, { node, onclose: () => {} });

    // Assert
    expect(await screen.findByText(/too large to edit here/)).toBeInTheDocument();
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(screen.getByRole('link', { name: 'Download' })).toHaveAttribute('download', 'app.log');
    expect(server.requests.some((r) => r.path.endsWith('/content'))).toBe(false);
  });

  it('does not open bytes that are not text', async () => {
    // Arrange
    const node = textFile('data.txt', new Uint8Array([0xff, 0xfe, 0x00]));

    // Act
    render(TextEditor, { node, onclose: () => {} });

    // Assert
    expect(await screen.findByText(/not plain text/)).toBeInTheDocument();
    expect(screen.queryByRole('textbox')).toBeNull();
  });
});
