import { beforeEach, describe, expect, it, vi } from 'vitest';
import { patternBytes, sameBytes } from '../../../tests/support/files';
import { VaultServer, browser, freshStorage } from '../../../tests/support/vault';

// AZ-4713 (ADR-021): a vault shared with one passphrase. The owner and the member are two browsers of two accounts.
const PASSPHRASE = 'correct horse battery staple wagon';
const OTHER = 'another horse battery staple wagon';
const SHARE = 'share-1';
const MEMBER = 'account-2';

type Page = ReturnType<typeof browser>;

async function ownerWithVault(server = new VaultServer()) {
  const owner = browser(server, freshStorage());
  await owner.store.startCreate();
  await owner.store.create(PASSPHRASE, 'Vault');
  owner.store.recoveryKeySaved();
  return { server, owner, root: owner.store.rootId ?? '' };
}

async function addFile(page: Page, parent: string, file: File) {
  page.store.addFiles([file], parent);
  await vi.waitFor(() => expect(page.store.jobs).toEqual([]), { timeout: 20_000 });
}

async function labels(page: Page, server: VaultServer, root: string) {
  const nodes = server.nodes.filter((node) => node.parent_id === root);
  await page.store.openNames(nodes);
  return page.store.entriesOf(nodes).map((entry) => entry.label);
}

beforeEach(() => localStorage.clear());

describe('a vault shared with one passphrase', () => {
  it('opens for a member with the owner passphrase, decrypts names and files, and reports a wrong one on the share', async () => {
    // Arrange
    const { server, owner, root } = await ownerWithVault();
    const bytes = patternBytes(70_000);
    await addFile(owner, root, new File([bytes], 'plan.pdf'));
    server.shares.push({ share_id: SHARE, role: 'viewer', owner_name: 'Olena' });
    const member = browser(server, freshStorage(), MEMBER);

    // Act
    await member.store.load(null, SHARE);
    const locked = { phase: member.store.phase, sharedBy: member.store.sharedBy };
    await member.store.unlock(OTHER, 'passphrase');
    const wrong = member.store.phase;
    await member.store.unlock(PASSPHRASE, 'passphrase');
    const names = await labels(member, server, root);
    const file = server.nodes.find((node) => node.parent_id === root);
    if (file) await member.store.download(file);
    const change = await member.store.changePassphrase(OTHER);

    // Assert
    expect(locked).toEqual({ phase: 'locked', sharedBy: { owner: 'Olena', canEdit: false } });
    expect(wrong).toBe('locked');
    expect(server.sharedUnlockFailures).toBe(1);
    expect(server.unlockFailures).toBe(0);
    expect(member.store.phase).toBe('open');
    expect(names).toEqual(['plan.pdf']);
    expect(member.saved.map((saved) => saved.name)).toEqual(['plan.pdf']);
    expect(sameBytes(new Uint8Array(await member.saved[0]!.file.arrayBuffer()), bytes)).toBe(true);
    expect(server.readsThrough.filter((through) => through === SHARE).length).toBeGreaterThan(1);
    expect(change).toEqual({ code: 'Closed' });
  });

  it('uploads through the share for an editor, and the owner opens what the member added', async () => {
    // Arrange
    const { server, owner, root } = await ownerWithVault();
    server.shares.push({ share_id: SHARE, role: 'editor', owner_name: 'Olena' });
    const member = browser(server, freshStorage(), MEMBER);
    await member.store.load(null, SHARE);
    await member.store.unlock(PASSPHRASE, 'passphrase');
    const bytes = patternBytes(5_000);

    // Act
    await addFile(member, root, new File([bytes], 'notes.txt'));
    const names = await labels(owner, server, root);
    const file = server.nodes.find((node) => node.parent_id === root);
    if (file) await owner.store.download(file);

    // Assert
    expect(member.store.sharedBy?.canEdit).toBe(true);
    expect(member.uploads.map((upload) => upload.shareId)).toEqual([SHARE]);
    expect(names).toEqual(['notes.txt']);
    expect(sameBytes(new Uint8Array(await owner.saved[0]!.file.arrayBuffer()), bytes)).toBe(true);
  });

  it('keeps the member own vault record and the shared one apart, both ways', async () => {
    // Arrange
    const storage = freshStorage();
    const own = browser(new VaultServer(), storage, MEMBER);
    await own.store.startCreate();
    await own.store.create(OTHER, 'Mine');
    own.store.recoveryKeySaved();
    const { server } = await ownerWithVault();
    server.shares.push({ share_id: SHARE, role: 'viewer', owner_name: 'Olena' });
    const shared = browser(server, storage, MEMBER);
    const ownKey = `vault-known:${MEMBER}:own:${own.store.vaultId}`;
    const ownRecord = storage.getItem(ownKey);

    // Act
    await shared.store.load(null, SHARE);
    await shared.store.unlock(PASSPHRASE, 'passphrase');
    const sharedPhase = shared.store.phase;
    own.store.lock();
    await own.store.unlock(OTHER, 'passphrase');

    // Assert
    expect(sharedPhase).toBe('open');
    expect(own.store.phase).toBe('open');
    expect(ownRecord).not.toBeNull();
    expect(storage.getItem(ownKey)).toBe(ownRecord);
    expect(storage.getItem(`vault-known:${MEMBER}:shared:${server.vault?.id}`)).not.toBeNull();
  });

  it('says that the vault is not shared any more when the share ended', async () => {
    // Arrange
    const { server } = await ownerWithVault();
    const member = browser(server, freshStorage(), MEMBER);

    // Act
    await member.store.load(null, SHARE);

    // Assert
    expect(member.store.phase).toBe('ended');
  });
});
