import { beforeEach, describe, expect, it } from 'vitest';
import { VaultServer, browser, freshStorage } from '../../../tests/support/vault';
import { VaultList } from './list.svelte';

// AZ-4754: an account has several vaults. Each is remembered on its own, and one never stands in for another.
const FIRST = 'correct horse battery staple wagon';
const SECOND = 'another horse battery staple wagon';
const OLD_KEY = 'vault-known:account-1';

type Page = ReturnType<typeof browser>;

async function create(page: Page, passphrase: string, name: string): Promise<string> {
  await page.store.startCreate();
  await page.store.create(passphrase, name);
  page.store.recoveryKeySaved();
  return page.store.vaultId ?? '';
}

async function withTwo(storage: Storage = localStorage) {
  const server = new VaultServer();
  const page = browser(server, storage);
  const first = await create(page, FIRST, 'Private');
  const second = await create(page, SECOND, 'Family');
  page.store.close();
  return { server, page, first, second };
}

const headerOf = (server: VaultServer, id: string) =>
  server.vaults.find((vault) => vault.id === id) as VaultServer['vaults'][number];

beforeEach(() => localStorage.clear());

describe('several vaults of one account', () => {
  it('opens each with its own passphrase, by its own id or the id of its folder', async () => {
    // Arrange
    const { server, page, first, second } = await withTwo();
    const { store } = page;

    // Act
    await store.load(first);
    await store.unlock(SECOND, 'passphrase');
    const wrong = store.phase;
    await store.unlock(FIRST, 'passphrase');
    const private_ = { name: store.name, phase: store.phase };
    await store.load(headerOf(server, second).root);
    const family = { id: store.vaultId, name: store.name, phase: store.phase };
    await store.unlock(SECOND, 'passphrase');

    // Assert
    expect(wrong).toBe('locked');
    expect(private_).toEqual({ name: 'Private', phase: 'open' });
    expect(family).toEqual({ id: second, name: 'Family', phase: 'locked' });
    expect(store.phase).toBe('open');
  });

  it('says so when the account has no vault at the address', async () => {
    // Arrange
    const { page } = await withTwo();

    // Act
    await page.store.load('vault-of-somebody-else');

    // Assert
    expect(page.store.phase).toBe('missing');
  });

  it('drops the answer about one vault that comes after the person went to another', async () => {
    // Arrange
    const { server, page, first, second } = await withTwo();
    const { store } = page;
    await store.load(first);
    const { getVault } = server.api;
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    server.api.getVault = (async (id: string) => {
      if (id === first) await held;
      return getVault(id);
    }) as typeof getVault;

    // Act
    const late = store.unlock(FIRST, 'passphrase');
    store.close();
    await store.load(second);
    answer();
    await late;
    const shown = { id: store.vaultId, phase: store.phase, problem: store.problem };
    await store.unlock(SECOND, 'passphrase');

    // Assert
    expect(shown).toEqual({ id: second, phase: 'locked', problem: null });
    expect(store.phase).toBe('open');
  });
});

describe('leaving a vault while something is under way', () => {
  it('leaves the vault the person went to alone when making another one fails late', async () => {
    // Arrange
    const { server, page, first } = await withTwo();
    const { store } = page;
    const folders = server.nodes.length;
    let fail = () => {};
    const asked = new Promise<void>((reached) => {
      server.api.postVault = (() => {
        reached();
        return new Promise((resolve) => {
          const error = { kind: 'http', code: 'internal', status: 500, retryAfterSeconds: null };
          fail = () => resolve({ ok: false, error });
        });
      }) as never;
    });
    await store.startCreate();

    // Act
    const making = store.create(SECOND, 'Third');
    await asked;
    store.close();
    await store.load(first);
    await store.unlock(FIRST, 'passphrase');
    fail();
    await making;
    const change = await store.changePassphrase(SECOND);

    // Assert
    expect([store.phase, store.problem, change]).toEqual(['open', null, 'changed']);
    expect(server.nodes).toHaveLength(folders);
  });

  it('says nothing of a wrong passphrase on the page of another vault', async () => {
    // Arrange
    const { server, page, first, second } = await withTwo();
    const { store } = page;
    let answer = () => {};
    const asked = new Promise<void>((reached) => {
      server.api.postVaultUnlockFailure = (() => {
        reached();
        return new Promise((resolve) => (answer = () => resolve({ ok: true, value: undefined })));
      }) as never;
    });
    await store.load(first);

    // Act
    const wrong = store.unlock(SECOND, 'passphrase');
    await asked;
    store.close();
    await store.load(second);
    answer();
    await wrong;

    // Assert
    expect([store.vaultId, store.problem]).toEqual([second, null]);
  });

  it('says which recovery key was not saved, until one is', async () => {
    // Arrange
    const { page, first } = await withTwo();
    const { store } = page;
    await store.startCreate();
    await store.create(SECOND, 'Third');
    const third = store.vaultId;

    // Act
    store.close();
    const left = store.keyNotSaved;
    await store.load(first);
    await store.unlock(FIRST, 'passphrase');
    await store.newRecoveryKey(FIRST);
    store.recoveryKeySaved();
    const afterAnother = store.keyNotSaved;
    await store.load(third);
    await store.unlock(SECOND, 'passphrase');
    await store.newRecoveryKey(SECOND);
    store.recoveryKeySaved();

    // Assert
    expect([left, afterAnother, store.keyNotSaved]).toEqual(['Third', 'Third', null]);
  });
});

describe('what the browser remembers of several vaults (D53)', () => {
  it('keeps the record of every vault when another one is made', async () => {
    // Act
    const { first, second } = await withTwo();

    // Assert
    expect(Object.keys(localStorage).sort()).toEqual(
      [`${OLD_KEY}:own:${first}`, `${OLD_KEY}:own:${second}`].sort(),
    );
  });

  it('refuses one vault offered at the address of another', async () => {
    // Arrange
    const { server, page, first, second } = await withTwo();
    headerOf(server, first).header = headerOf(server, second).header;
    await page.store.load(first);

    // Act
    await page.store.unlock(SECOND, 'passphrase');

    // Assert
    expect(page.store.phase).toBe('replaced');
  });

  it('refuses an older header also when the server offers it as a new vault', async () => {
    // Arrange
    const { server, page, first } = await withTwo();
    const { header } = headerOf(server, first);
    await page.store.load(first);
    await page.store.unlock(FIRST, 'passphrase');
    await page.store.changePassphrase(SECOND);
    server.vaults.push({ id: 'new', root: headerOf(server, first).root, header });
    await page.store.load('new');

    // Act
    await page.store.unlock(FIRST, 'passphrase');

    // Assert
    expect(page.store.phase).toBe('replaced');
  });

  it('asks once before it opens a vault that is new to a browser which knows others', async () => {
    // Arrange
    const { server, page, second } = await withTwo();
    const elsewhere = await create(browser(server, freshStorage()), FIRST, 'Work');
    const { store } = page;

    // Act
    await store.load(elsewhere);
    const asked = store.phase;
    await store.unlock(FIRST, 'passphrase');
    const withoutAnswer = store.phase;
    store.accept();
    await store.unlock(FIRST, 'passphrase');
    const opened = store.phase;
    await store.load(second);
    await store.load(elsewhere);

    // Assert
    expect([asked, withoutAnswer, opened]).toEqual(['unfamiliar', 'unfamiliar', 'open']);
    expect(store.phase).toBe('locked');
  });

  it('asks nothing in a browser that has opened no vault yet', async () => {
    // Arrange
    const { server, first } = await withTwo();
    const { store } = browser(server, freshStorage());

    // Act
    await store.load(first);

    // Assert
    expect(store.phase).toBe('locked');
  });

  it('keeps the old record until the vault that the person accepted has opened', async () => {
    // Arrange
    const { server, page, first, second } = await withTwo();
    const key = `${OLD_KEY}:own:${first}`;
    const before = localStorage.getItem(key);
    headerOf(server, first).header = headerOf(server, second).header;
    await page.store.load(first);
    await page.store.unlock(SECOND, 'passphrase');

    // Act
    page.store.accept();
    await page.store.unlock(FIRST, 'passphrase');
    const notOpened = localStorage.getItem(key);
    await page.store.unlock(SECOND, 'passphrase');

    // Assert
    expect(notOpened).toBe(before);
    expect(page.store.phase).toBe('open');
    expect(localStorage.getItem(key)).not.toBe(before);
  });

  it('refuses an older header again after the person accepted one and changed the passphrase', async () => {
    // Arrange
    const { server, page } = await withTwo();
    const elsewhere = await create(browser(server, freshStorage()), FIRST, 'Work');
    const { store } = page;
    const { header } = headerOf(server, elsewhere);
    await store.load(elsewhere);
    store.accept();
    await store.unlock(FIRST, 'passphrase');
    await store.changePassphrase(SECOND);
    store.lock();
    headerOf(server, elsewhere).header = header;

    // Act
    await store.unlock(FIRST, 'passphrase');

    // Assert
    expect(store.phase).toBe('replaced');
  });

  it('compares with the newest record of a vault, and keeps one record of it', async () => {
    // Arrange: a page of the version before, still open in another tab, stored a newer record under the old key.
    const { server, page, first } = await withTwo();
    const { store } = page;
    const key = `${OLD_KEY}:own:${first}`;
    const older = { header: headerOf(server, first).header, record: localStorage.getItem(key) };
    await store.load(first);
    await store.unlock(FIRST, 'passphrase');
    await store.changePassphrase(SECOND);
    const newer = headerOf(server, first).header;
    localStorage.setItem(OLD_KEY, localStorage.getItem(key) ?? '');
    localStorage.setItem(key, older.record ?? '');
    headerOf(server, first).header = older.header;

    // Act
    await store.load(first);
    await store.unlock(FIRST, 'passphrase');
    const old = store.phase;
    headerOf(server, first).header = newer;
    await store.load(first);
    await store.unlock(SECOND, 'passphrase');

    // Assert
    expect(old).toBe('replaced');
    expect(store.phase).toBe('open');
    expect(localStorage.getItem(OLD_KEY)).toBeNull();
    expect(localStorage.getItem(key)).not.toBe(older.record);
  });

  it('takes over the record of the time with one vault, and still refuses an older header by it', async () => {
    // Arrange
    const server = new VaultServer();
    const page = browser(server);
    const id = await create(page, FIRST, 'Vault');
    const { header } = headerOf(server, id);
    await page.store.changePassphrase(SECOND);
    localStorage.setItem(OLD_KEY, localStorage.getItem(`${OLD_KEY}:own:${id}`) ?? '');
    localStorage.removeItem(`${OLD_KEY}:own:${id}`);
    const newest = headerOf(server, id).header;

    // Act
    headerOf(server, id).header = header;
    await page.store.load(id);
    await page.store.unlock(FIRST, 'passphrase');
    const older = page.store.phase;
    headerOf(server, id).header = newest;
    await page.store.load(id);
    await page.store.unlock(SECOND, 'passphrase');

    // Assert
    expect(older).toBe('replaced');
    expect(page.store.phase).toBe('open');
    expect(Object.keys(localStorage)).toEqual([`${OLD_KEY}:own:${id}`]);
  });
});

describe('the list of vaults', () => {
  it('has the own ones with their names, marks one in the trash, and has the ones shared with the person', async () => {
    // Arrange
    const { server, first, second } = await withTwo();
    server.shares.push({ share_id: 'share-1', role: 'viewer', owner_name: 'Olena' });
    server.trashRoot();
    const list = new VaultList(server.api as never);

    // Act
    await list.load();

    // Assert
    expect(list.status).toBe('ready');
    expect(list.own.map(({ id, folder, trashed }) => [id, folder.name, trashed])).toEqual([
      [first, 'Private', true],
      [second, 'Family', false],
    ]);
    expect(list.shared.map((share) => share.share_id)).toEqual(['share-1']);
  });
});
