import { beforeEach, describe, expect, it, vi } from 'vitest';
import { patternBytes, sameBytes } from '../../../tests/support/files';
import { VaultServer, browser, freshStorage } from '../../../tests/support/vault';
import type { NodeView } from '$lib/api';

const PASSPHRASE = 'correct horse battery staple wagon';
const OTHER = 'another horse battery staple wagon';

type Page = ReturnType<typeof browser>;

async function withVault() {
  const server = new VaultServer();
  const page = browser(server);
  await page.store.startCreate();
  await page.store.create(PASSPHRASE, 'Vault');
  const recoveryKey = page.store.recoveryKey ?? '';
  page.store.recoveryKeySaved();
  return { server, page, recoveryKey, root: page.store.rootId ?? '' };
}

async function add(page: Page, root: string, files: File[]) {
  page.store.addFiles(files, root);
  await vi.waitFor(
    () => expect(page.store.jobs.every((job) => job.state === 'failed')).toBe(true),
    {
      timeout: 20_000,
    },
  );
}

const inVault = (server: VaultServer, root: string) =>
  server.nodes.filter((node) => node.parent_id === root);

async function labels(page: Page, nodes: NodeView[]) {
  await page.store.openNames(nodes);
  return page.store.entriesOf(nodes).map((entry) => entry.label);
}

beforeEach(() => localStorage.clear());

describe('making and opening the vault', () => {
  it('creates a vault only with a passphrase the core accepts, and shows the recovery key once (AC-1)', async () => {
    // Arrange
    const server = new VaultServer();
    const { store } = browser(server);
    await store.startCreate();
    const before = store.phase;

    // Act
    await store.create('abcdefghijk', 'Vault');
    const short = store.problem;
    await store.create('password1234', 'Vault');
    const weak = store.problem;
    const made = server.nodes.length;
    await store.create((await store.suggestPassphrase()) ?? '', 'Vault');
    const recoveryKey = store.recoveryKey;
    store.recoveryKeySaved();

    // Assert
    expect(before).toBe('create');
    expect(short).toBe('Use at least 12 characters.');
    expect(weak).toMatch(/Too easy to guess/);
    expect(made).toBe(0);
    expect(recoveryKey).toMatch(/^[0-9A-Z]{4}([ -][0-9A-Z]{4}){13}$/);
    expect(store.recoveryKey).toBeNull();
    expect(store.phase).toBe('open');
  });

  it('keeps a vault that the server made although its answer was lost', async () => {
    // Arrange
    const server = new VaultServer();
    const { store } = browser(server);
    await store.startCreate();
    server.loseAnswer = true;

    // Act
    await store.create(PASSPHRASE, 'Vault');

    // Assert
    expect(store.phase).toBe('recovery');
    expect(store.recoveryKey).not.toBeNull();
    expect(server.nodes.map((node) => node.node_id)).toEqual([server.vault?.root]);
    expect(await store.changePassphrase(OTHER)).toBe('changed');
  });

  it('keeps no recovery key when the person leaves while the vault is made', async () => {
    // Arrange
    const server = new VaultServer();
    const { store } = browser(server);
    await store.startCreate();
    const post = server.api.postVault;
    server.api.postVault = (body) => {
      store.lock();
      return post(body);
    };

    // Act
    await store.create(PASSPHRASE, 'Vault');
    const left = { phase: store.phase, recoveryKey: store.recoveryKey };
    await store.unlock(PASSPHRASE, 'passphrase');

    // Assert
    expect(left).toEqual({ phase: 'locked', recoveryKey: null });
    expect(store.phase).toBe('open');
  });

  it('opens with the passphrase or the recovery key, and reports a wrong passphrase once (AC-2)', async () => {
    // Arrange
    const { server, page, recoveryKey } = await withVault();
    const { store } = page;
    store.lock();

    // Act
    await store.unlock(OTHER, 'passphrase');
    const wrong = { phase: store.phase, problem: store.problem, reports: server.unlockFailures };
    await store.unlock(PASSPHRASE, 'passphrase');
    const byPassphrase = store.phase;
    store.lock();
    await store.unlock(recoveryKey, 'recovery');

    // Assert
    expect(wrong).toEqual({
      phase: 'locked',
      problem: 'This passphrase does not open the vault.',
      reports: 1,
    });
    expect(byPassphrase).toBe('open');
    expect(store.phase).toBe('open');
    expect(server.unlockFailures).toBe(1);
  });

  it('ends the Worker on lock, forgets every name, and keeps no secret in the storage (AC-7, AC-9)', async () => {
    // Arrange
    const { server, page, recoveryKey, root } = await withVault();
    await add(page, root, [new File(['x'], 'Will.odt')]);
    const nodes = inVault(server, root);
    const open = await labels(page, nodes);

    // Act
    page.store.lock();

    // Assert
    expect(open).toEqual(['Will.odt']);
    expect(page.workers.every((worker) => worker.ended)).toBe(true);
    expect(page.store.entriesOf(nodes)).toEqual([]);
    expect(page.store.phase).toBe('locked');
    const stored = JSON.stringify({ ...localStorage });
    expect(Object.keys(localStorage)).toEqual([`vault-known:account-1:own:${server.vault?.id}`]);
    for (const secret of [PASSPHRASE, recoveryKey, 'Will']) expect(stored).not.toContain(secret);
  });
});

describe('files', () => {
  it('sends only encrypted bytes and names, and gets the file back (AC-3)', async () => {
    // Arrange
    const { server, page, root } = await withVault();
    const content = patternBytes(2 * 1024 * 1024 + 5);

    // Act
    await add(page, root, [new File([content], 'Passport scan.pdf')]);
    const nodes = inVault(server, root);
    const [node] = nodes as [NodeView];
    await page.store.openNames(nodes);
    await page.store.download(node);

    // Assert
    const stored = server.contentOf(node);
    expect(node.name).toMatch(/^[\w-]{1444}$/);
    expect(Object.keys(stored.meta)).toEqual(['vault_envelope']);
    expect(stored.bytes.length).toBe(content.length + 3 * 16);
    expect(Buffer.from(stored.bytes).includes(Buffer.from(content.slice(0, 32)))).toBe(false);
    expect(page.saved.map(({ name }) => name)).toEqual(['Passport scan.pdf']);
    const saved = new Uint8Array((await page.saved[0]?.file.arrayBuffer()) ?? new ArrayBuffer(0));
    expect(sameBytes(saved, content)).toBe(true);
  });

  it('refuses a file above the limit before anything is sent (AC-4)', async () => {
    // Arrange
    const { server, page, root } = await withVault();
    server.fileLimit = 1000;
    await page.store.load();
    await page.store.unlock(PASSPHRASE, 'passphrase');

    // Act
    const files = [
      new File([new Uint8Array(1000)], 'fits'),
      new File([new Uint8Array(1001)], 'Holiday.mov'),
    ];
    await add(page, root, files);

    // Assert
    expect(page.uploads).toHaveLength(1);
    expect(page.store.jobs.map(({ name, error }) => [name, error])).toEqual([
      ['Holiday.mov', 'It is 1 kB. A file in the vault can be up to 1 kB.'],
    ]);
  });

  it('saves nothing of a file that the server swapped or cut (AC-5)', async () => {
    // Arrange
    const { server, page, root } = await withVault();
    await add(page, root, [new File(['one one'], 'one'), new File(['two two'], 'two')]);
    const nodes = inVault(server, root);
    await page.store.openNames(nodes);
    const [one, two] = nodes.map((node) => server.contentOf(node)) as [
      ReturnType<typeof server.contentOf>,
      ReturnType<typeof server.contentOf>,
    ];
    [one.bytes, two.bytes] = [two.bytes, one.bytes.slice(0, 10)];

    // Act
    for (const node of nodes) await page.store.download(node);

    // Assert
    expect(page.saved).toEqual([]);
    expect(page.store.jobs.map((job) => job.error)).toEqual([
      'This file was changed or damaged on the server. Nothing was saved.',
      'This file was changed or damaged on the server. Nothing was saved.',
    ]);
  });
});

describe('names (AC-12)', () => {
  it('refuses a name that is not allowed or too long before it is sealed', async () => {
    // Arrange
    const { page } = await withVault();

    // Act
    const longest = await page.store.sealFolderName('ї'.repeat(256));
    const tooLong = await page.store.sealFolderName('ї'.repeat(257));
    const slash = await page.store.sealFolderName('a/b');

    // Assert
    expect(longest.ok).toBe(true);
    expect(tooLong).toMatchObject({ ok: false, failure: { code: 'NameTooLong', detail: 256 } });
    expect(slash).toMatchObject({
      ok: false,
      failure: { code: 'NameNotAllowed', detail: 'Slash' },
    });
  });

  it('lists a conflict copy with its suffix before the extension, and an altered name as unreadable', async () => {
    // Arrange
    const { server, page, root } = await withVault();
    await add(page, root, [new File(['x'], 'Will.odt'), new File(['y'], 'apple.txt')]);
    const nodes = inVault(server, root);
    const [will, apple] = nodes as [NodeView, NodeView];
    const copy = { ...will, node_id: 'copy', name: `${will.name} (conflict copy 2026-12-15)` };
    const altered = {
      ...apple,
      node_id: 'altered',
      name: apple.name.replace(/^./, (c) => (c === 'A' ? 'B' : 'A')),
    };

    // Act
    const listed = await labels(page, [altered, will, copy, apple]);

    // Assert
    expect(listed).toEqual(['apple.txt', 'Will (conflict copy 2026-12-15).odt', 'Will.odt', null]);
  });

  it('keeps a renamed file readable', async () => {
    // Arrange
    const { server, page, root } = await withVault();
    await add(page, root, [new File(['the will'], 'Will.odt')]);
    const [node] = inVault(server, root) as [NodeView];
    await page.store.openNames([node]);

    // Act
    const sealed = await page.store.sealNewName(node, 'Last will.odt');
    if (sealed.ok) node.name = sealed.value;
    await page.store.openNames([node]);
    await page.store.download(node);

    // Assert
    expect(page.saved[0]?.name).toBe('Last will.odt');
    expect(await page.saved[0]?.file.text()).toBe('the will');
  });
});

describe('a vault that is not the one this browser knows (AC-13, D53)', () => {
  it('refuses an older header until the person says that the server was restored', async () => {
    // Arrange
    const { server, page } = await withVault();
    const { store } = page;
    const before = server.vault?.header ?? '';
    const changed = await store.changePassphrase(OTHER);
    store.lock();
    if (server.vault) server.vault.header = before;

    // Act
    await store.unlock(PASSPHRASE, 'passphrase');
    const refused = { phase: store.phase, reports: server.unlockFailures };
    store.accept();
    await store.unlock(PASSPHRASE, 'passphrase');

    // Assert
    expect(changed).toBe('changed');
    expect(refused).toEqual({ phase: 'replaced', reports: 0 });
    expect(store.phase).toBe('open');
  });

  it('does not change the passphrase over another device, and then works with the newer header (AC-6)', async () => {
    // Arrange
    const { server, page } = await withVault();
    const second = browser(server, freshStorage());
    await second.store.load(server.vault?.id);
    await second.store.unlock(PASSPHRASE, 'passphrase');
    await second.store.changePassphrase(OTHER);
    const theirs = server.vault?.header;
    const remembered = localStorage.getItem(`vault-known:account-1:own:${server.vault?.id}`);

    // Act
    const stale = await page.store.changePassphrase('yet another horse battery staple');
    const after = {
      header: server.vault?.header,
      record: localStorage.getItem(`vault-known:account-1:own:${server.vault?.id}`),
    };
    const again = await page.store.changePassphrase('yet another horse battery staple');

    // Assert
    expect(stale).toBe('changedElsewhere');
    expect(after).toEqual({ header: theirs, record: remembered });
    expect(again).toBe('changed');
    expect(localStorage.getItem(`vault-known:account-1:own:${server.vault?.id}`)).not.toBe(
      remembered,
    );
  });

  it('says so too when another tab of this browser changed the passphrase, and then works', async () => {
    // Arrange
    const { server, page } = await withVault();
    const tab = browser(server);
    await tab.store.load(server.vault?.id);
    await tab.store.unlock(PASSPHRASE, 'passphrase');
    await tab.store.changePassphrase(OTHER);

    // Act
    const stale = await page.store.changePassphrase('yet another horse battery staple');
    const again = await page.store.changePassphrase('yet another horse battery staple');

    // Assert
    expect([stale, again]).toEqual(['changedElsewhere', 'changed']);
  });
});

describe('a vault in the trash (AZ-4700)', () => {
  it('offers the restore while the vault folder is in the trash, and opens the vault as before after it', async () => {
    // Arrange
    const { server, page } = await withVault();
    server.trashRoot();
    const fresh = browser(server);
    await fresh.store.load(server.vault?.id);
    const before = fresh.store.phase;

    // Act
    await fresh.store.restoreFromTrash();

    // Assert
    expect(before).toBe('trashed');
    expect(fresh.store.phase).toBe('locked');
    expect(fresh.store.problem).toBeNull();
    expect(page.store.phase).toBe('open');
  });

  it('says what to do when the vault went with the folder above it', async () => {
    // Arrange
    const { server } = await withVault();
    server.trashRoot();
    const fresh = browser(server);
    await fresh.store.load(server.vault?.id);
    server.api.postTrashRestoration = () =>
      Promise.resolve({
        ok: false as const,
        error: { kind: 'http', code: 'not_found', status: 404, retryAfterSeconds: null },
      }) as never;

    // Act
    await fresh.store.restoreFromTrash();

    // Assert
    expect(fresh.store.phase).toBe('trashed');
    expect(fresh.store.problem).toMatch(/Restore that folder in the Trash/);
  });
});

describe('a new recovery key (backlog new-recovery-key-for-a-vault)', () => {
  it('shows a new key once; it opens the vault, the old one and the passphrase as before', async () => {
    // Arrange
    const { page, recoveryKey } = await withVault();
    const { store } = page;

    // Act
    const made = await store.newRecoveryKey(PASSPHRASE);
    const shown = {
      phase: store.phase,
      key: store.recoveryKey ?? '',
      replaced: store.recoveryReplaced,
    };
    store.recoveryKeySaved();
    store.lock();
    await store.unlock(recoveryKey, 'recovery');
    const byOld = store.phase;
    await store.unlock(shown.key, 'recovery');
    const byNew = store.phase;
    store.lock();
    await store.unlock(PASSPHRASE, 'passphrase');

    // Assert
    expect(made).toBe('changed');
    expect(shown.phase).toBe('recovery');
    expect(shown.key).toMatch(/^[0-9A-Z]{4}([ -][0-9A-Z]{4}){13}$/);
    expect(shown.key).not.toBe(recoveryKey);
    expect(shown.replaced).toBe(true);
    expect(byOld).toBe('locked');
    expect(byNew).toBe('open');
    expect(store.phase).toBe('open');
  });

  it('makes nothing with a wrong passphrase', async () => {
    // Arrange
    const { server, page } = await withVault();
    const before = server.vault?.header;

    // Act
    const refused = await page.store.newRecoveryKey(OTHER);

    // Assert
    expect(refused).toEqual({ code: 'WrongPassphraseOrTampered' });
    expect(server.vault?.header).toBe(before);
    expect(page.store.phase).toBe('open');
  });

  it('refuses the old header, and so the old key, in a browser that has seen the new one', async () => {
    // Arrange
    const { server, page, recoveryKey } = await withVault();
    const before = server.vault?.header ?? '';
    await page.store.newRecoveryKey(PASSPHRASE);
    page.store.recoveryKeySaved();
    page.store.lock();
    if (server.vault) server.vault.header = before;

    // Act
    await page.store.unlock(recoveryKey, 'recovery');

    // Assert
    expect(page.store.phase).toBe('replaced');
  });
});

describe('files on their way into the vault, taken together (AZ-4778)', () => {
  it('counts what got in, leaves out what was refused, and starts anew with the next files', async () => {
    // Arrange
    const { server, page, root } = await withVault();
    server.fileLimit = 1000;
    await page.store.load();
    await page.store.unlock(PASSPHRASE, 'passphrase');

    // Act
    await add(page, root, [
      new File([patternBytes(500)], 'a'),
      new File([patternBytes(2000)], 'too large'),
      new File([patternBytes(500)], 'with/slash'),
      new File([], 'empty'),
    ]);
    const { files, done, name } = page.store.adding;
    const percent = page.store.addingPercent();
    await add(page, root, [new File(['x'], 'next')]);

    // Assert
    expect({ files, done, name, percent }).toEqual({
      files: 2,
      done: 2,
      name: '2 files',
      percent: 100,
    });
    expect(page.store.adding.name).toBe('next');
    expect(inVault(server, root)).toHaveLength(3);
  });

  it('takes an empty file and gives it back', async () => {
    // Arrange
    const { server, page, root } = await withVault();

    // Act
    await add(page, root, [new File([], 'empty.txt')]);
    const [node] = inVault(server, root);
    await page.store.openNames(node ? [node] : []);
    if (node) await page.store.download(node);

    // Assert
    expect(page.store.jobs).toEqual([]);
    expect(page.saved.map(({ name, file }) => [name, file.size])).toEqual([['empty.txt', 0]]);
  });

  it('adds nothing more once cancelled, also not the file that is being encrypted', async () => {
    // Arrange
    const { server, page, root } = await withVault();

    // Act
    page.store.addFiles([new File(['a'], 'a'), new File(['b'], 'b')], root);
    const before = page.store.jobs.map((job) => job.state);
    page.store.cancelAdding();
    await add(page, root, [new File(['c'], 'c')]);

    // Assert
    expect(before).toEqual(['encrypting', 'waiting']);
    expect(inVault(server, root)).toHaveLength(1);
    expect(page.store.adding.files).toBe(1);
    expect(page.store.jobs).toEqual([]);
  });
});
