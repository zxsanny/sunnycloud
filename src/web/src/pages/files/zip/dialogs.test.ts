import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { folderStore } from '$lib/files';
import { transfer, type ZipEntry } from '$lib/transfer';
import { makeNode, TreeServer, type Node } from '../../../../tests/support/treeServer';
import PackDialog from './PackDialog.svelte';
import ZipDialog from './ZipDialog.svelte';

let server: TreeServer;
let zip: Node;
let note: Node;
const drop = vi.fn();
const onclose = vi.fn();
const entry = (at: number, path: string, encrypted = false): ZipEntry =>
  ({ at, path, size: 4, encrypted, folder: false }) as ZipEntry;

beforeEach(async () => {
  server = new TreeServer();
  vi.stubGlobal('fetch', (request: Request) => server.fetch(request));
  const extra = { size: 100, content_hash: 'ab'.repeat(32) };
  zip = server.add(server.root, { name: 'Trip.zip', kind: 'file', ...extra });
  note = server.add(server.root, { name: 'note.txt', kind: 'file' });
  await folderStore.open(null);
  await waitFor(() => expect(folderStore.items).toHaveLength(2));
  vi.spyOn(transfer, 'enqueueUpload').mockResolvedValue({ ok: true, value: [] });
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

const listed = (...value: ZipEntry[]) =>
  vi.spyOn(transfer.archives, 'list').mockResolvedValue({ ok: true, value });
const unzipped = (...paths: string[]) => ({
  ok: true as const,
  value: {
    value: {
      files: paths.map((path) => ({ file: new File(['text'], 'x'), relativePath: path })),
      folders: [],
    },
    drop,
  },
});

describe('the dialog of a zip (AZ-4933)', () => {
  it('extracts everything into a new folder, numbered when the name is taken', async () => {
    // Arrange
    const user = userEvent.setup();
    server.add(server.root, { name: 'Trip', kind: 'folder' });
    listed(entry(0, 'a.txt'), entry(1, 'in/b.txt'));
    vi.spyOn(transfer.archives, 'unzip').mockResolvedValue(unzipped('a.txt', 'in/b.txt'));
    render(ZipDialog, { node: zip, shareId: null, onclose });

    // Act
    await user.click(await screen.findByRole('button', { name: 'Extract all' }));
    await waitFor(() => expect(onclose).toHaveBeenCalled());

    // Assert
    const made = folderStore.items.find(({ name }) => name === 'Trip (2)');
    expect(made?.kind).toBe('folder');
    const [files, target] = vi.mocked(transfer.enqueueUpload).mock.calls[0] ?? [];
    expect(target).toBe(made?.node_id);
    expect(Array.from(files ?? [], (item) => 'relativePath' in item && item.relativePath)).toEqual([
      'a.txt',
      'in/b.txt',
    ]);
  });

  it('asks for the password of the chosen file only, and says when it is wrong', async () => {
    // Arrange
    const user = userEvent.setup();
    listed(entry(0, 'open.txt'), entry(1, 'secret.txt', true));
    const unzip = vi
      .spyOn(transfer.archives, 'unzip')
      .mockResolvedValueOnce({ ok: false, reason: 'WrongPassword' })
      .mockResolvedValueOnce(unzipped('secret.txt'));
    render(ZipDialog, { node: zip, shareId: null, onclose });

    // Act
    await user.click(await screen.findByRole('checkbox', { name: 'Select open.txt' }));
    expect(screen.queryByLabelText('Password of the zip')).toBeNull();
    await user.click(screen.getByRole('checkbox', { name: 'Select open.txt' }));
    await user.click(screen.getByRole('checkbox', { name: 'Select secret.txt' }));
    await user.type(screen.getByLabelText('Password of the zip'), 'guess');
    await user.click(screen.getByRole('button', { name: 'Extract 1 item' }));
    expect(await screen.findByText('This password does not open the zip.')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Extract 1 item' }));

    // Assert
    await waitFor(() => expect(onclose).toHaveBeenCalled());
    expect(unzip.mock.calls[0]?.[0]).toMatchObject({ entries: [1], password: 'guess' });
    expect(vi.mocked(transfer.enqueueUpload).mock.calls[0]?.[1]).toBe(zip.parent_id);
  });
});

describe('the dialog that makes a zip (AZ-4934)', () => {
  const packed = () =>
    vi.spyOn(transfer.archives, 'pack').mockResolvedValue({
      ok: true,
      value: { value: new File(['zip'], 'x'), drop },
    });

  it('packs only with a password that is long enough and typed twice the same', async () => {
    // Arrange
    const user = userEvent.setup();
    const pack = packed();
    render(PackDialog, { nodes: [note], onclose });
    await user.click(screen.getByRole('checkbox', { name: 'Protect with a password' }));
    const create = screen.getByRole('button', { name: 'Create zip' });

    // Act
    await user.type(screen.getByLabelText('Password'), 'four random words');
    await user.type(screen.getByLabelText('Password again'), 'four random word');
    await user.click(create);
    expect(await screen.findByText('The two passwords are not the same.')).toBeVisible();
    expect(pack).not.toHaveBeenCalled();
    await user.type(screen.getByLabelText('Password again'), 's');
    await user.click(create);

    // Assert
    await waitFor(() => expect(onclose).toHaveBeenCalled());
    expect(pack.mock.calls[0]?.[0]).toMatchObject({ password: 'four random words', into: null });
    const [files] = vi.mocked(transfer.enqueueUpload).mock.calls[0] ?? [];
    expect((files as File[])[0]?.name).toBe('note.zip');
  });

  it('adds to a protected zip after its password, as a new version of it', async () => {
    // Arrange
    const user = userEvent.setup();
    listed(entry(0, 'old.txt', true));
    const pack = packed();
    render(PackDialog, { nodes: [note], adding: true, onclose });

    // Act
    await user.click(screen.getByRole('button', { name: 'Add' }));
    await user.type(await screen.findByLabelText('Password of the zip'), 'its password');
    expect(pack).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Add' }));

    // Assert
    await waitFor(() => expect(onclose).toHaveBeenCalled());
    expect(pack.mock.calls[0]?.[0]).toMatchObject({ password: 'its password' });
    const [files, , , , made] = vi.mocked(transfer.enqueueUpload).mock.calls[0] ?? [];
    expect((files as File[])[0]?.name).toBe('Trip.zip');
    expect(made?.baseRevision).toBe(zip.current_revision);
  });

  it('does not offer the zip that is itself selected', () => {
    // Arrange
    const other = makeNode({ name: 'Other.zip', kind: 'file' });
    folderStore.upsert({ ...other, parent_id: zip.parent_id });

    // Act
    render(PackDialog, { nodes: [zip], adding: true, onclose });

    // Assert
    expect(screen.getAllByRole('option').map((option) => option.textContent)).toEqual([
      'Other.zip',
    ]);
  });
});
