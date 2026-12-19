import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import type { ApiError, NodeView } from '$lib/api';
import { UPLOAD_ERROR_TEXT } from '$lib/transfer';
import type { VaultResult } from './client';
import type { KnownRecord } from './known';
import type { VaultDeps, VaultJob, VaultPhase } from './types';
export type { VaultDeps, VaultJob, VaultPhase } from './types';
import { fromBase64, putNextHeader, toBase64, type HeaderEnd } from './header';
import { labelOf, sortEntries, type VaultEntry } from './names';
import type { OpenedName, VaultFailure } from './protocol';
import { failureText, NOT_OPEN_TEXT, tooLargeText, trashRestoreText } from './texts';

/** Encrypted files that wait for the server at one time, whichever is reached first: they take up browser storage. */
const MAX_SENDING = 8;

type Waiting = { job: VaultJob; file: File };

/** The vault page's state. Keys are in the Worker only; what is here is gone when the vault is locked. */
export class VaultStore {
  phase = $state<VaultPhase>('loading');
  /** Why the last step did not work, in words, for the form on screen. */
  problem = $state<string | null>(null);
  /** On screen only during the phase `recovery`. */
  recoveryKey = $state<string | null>(null);
  /** The recovery key shown replaces one: the old key no longer opens the vault. */
  recoveryReplaced = $state(false);
  rootId = $state<string | null>(null);
  jobs = $state<VaultJob[]>([]);
  /** What the lock cut off; the locked page says so. */
  cutOff = $state(0);
  /** The share the vault is reached through when somebody shares their vault with the person (ADR-021). */
  shareId = $state<string | null>(null);
  /** Of a shared vault: who owns it and whether the person may change it. */
  sharedBy = $state<{ owner: string; canEdit: boolean } | null>(null);

  /** Opened names by the sealed name; null for one that cannot be read. */
  private readonly names = new SvelteMap<string, OpenedName | null>();
  private vaultId: string | null = null;
  private record: KnownRecord | null = null;
  private header: { bytes: Uint8Array; etag: string } | null = null;
  private readonly waiting: Waiting[] = [];
  private pumping = false;
  private counter = 0;
  private maxBytes = 0;
  /** Raised by every lock: what an older call still brings back is dropped. */
  private session = 0;

  constructor(private readonly deps: VaultDeps) {}

  /** Finds the account's vault, or with `shareId` the vault somebody shares with the person. */
  async load(shareId: string | null = this.shareId) {
    this.phase = 'loading';
    this.problem = null;
    this.shareId = shareId;
    this.sharedBy = null;
    // Nothing of a vault loaded before stays: a failed load must not act on it.
    this.vaultId = null;
    this.rootId = null;
    this.header = null;
    this.record = null;
    if (shareId !== null) return this.loadShared(shareId);
    const accountId = await this.deps.accountId();
    const [vaults, limits] = [
      await this.deps.api.getVaults(),
      await this.deps.api.getServerLimits(),
    ];
    // The page moved to a vault shared with the person meanwhile: that load decides.
    if (this.shareId !== null) return;
    if (accountId === null || !vaults.ok || !limits.ok) {
      this.phase = 'failed';
      return;
    }
    this.record = this.deps.record(accountId, null);
    this.maxBytes = limits.value.vaultFileMax;
    const [vault] = vaults.value.items;
    this.vaultId = vault?.id ?? null;
    this.rootId = vault?.root_node_id ?? null;
    if (vault === undefined) {
      this.phase = 'none';
      return;
    }
    const root = await this.deps.api.getNode(vault.root_node_id);
    if (this.shareId !== null) return;
    this.phase = root.ok && root.value.state === 'tombstone' ? 'trashed' : 'locked';
  }

  /** The owner's vault through the share: the header comes with it. Only the owner restores it from the trash. */
  private async loadShared(shareId: string) {
    const { api } = this.deps;
    const accountId = await this.deps.accountId();
    const [shared, shares, limits] = [
      await api.getSharedVault(shareId),
      await api.getReceivedShares(),
      await api.getServerLimits(),
    ];
    if (shareId !== this.shareId) return;
    if (!shared.ok && shared.error.status === 404) {
      this.phase = 'ended';
      return;
    }
    const share = shares.ok
      ? shares.value.items.find((one) => one.share_id === shareId)
      : undefined;
    if (accountId === null || !shared.ok || !limits.ok || share === undefined) {
      this.phase = 'failed';
      return;
    }
    const { id, root_node_id: root, header, etag } = shared.value;
    this.record = this.deps.record(accountId, id);
    this.maxBytes = limits.value.vaultFileMax;
    this.vaultId = id;
    this.rootId = root;
    this.header = { bytes: fromBase64(header), etag };
    this.sharedBy = { owner: share.owner_name, canEdit: share.role === 'editor' };
    this.phase = 'locked';
  }

  /** Brings the vault's folder back from the trash, with everything deleted with it. */
  async restoreFromTrash() {
    if (this.rootId === null) return;
    this.problem = null;
    const restored = await this.deps.api.postTrashRestoration(this.rootId);
    if (restored.ok) {
      await this.load();
      return;
    }
    this.problem = trashRestoreText(restored.error.code);
  }

  get fileLimit() {
    return this.maxBytes;
  }

  startCreate() {
    this.problem = null;
    this.phase = 'create';
  }

  cancelCreate() {
    this.deps.client.end();
    this.problem = null;
    this.phase = 'none';
  }

  async suggestPassphrase(): Promise<string | null> {
    const made = await this.deps.client.call('generatePassphrase', {});
    return made.ok ? made.value : this.refuse(made.failure);
  }

  /** Makes the keys here, then the vault's folder and the vault on the server. */
  async create(passphrase: string, name: string) {
    this.problem = null;
    const { session } = this;
    const { api, client } = this.deps;
    const made = await client.call('create', { passphrase, name });
    if (!made.ok) return this.refuse(made.failure);
    const root = await api.getNodesRoot();
    const folder = root.ok ? await api.postNode(root.value.node_id, name) : root;
    if (!folder.ok) {
      client.end();
      this.problem =
        folder.error.code === 'name_conflict'
          ? 'Your files already have a folder with this name. Choose another name for the vault.'
          : 'The vault could not be created. Try again.';
      return null;
    }
    const { node_id } = folder.value;
    const vault = await this.postVault(node_id, made.value.header);
    if (!vault.ok) {
      client.end();
      if (vault.error.kind === 'network') {
        this.problem =
          'The connection was lost. Reload the page to see whether the vault was made.';
        return null;
      }
      const removed = await api.deleteNode(node_id);
      if (!removed.ok) console.warn('An empty folder was left behind.', removed.error.code);
      // Another device may have made the vault a moment ago.
      if (vault.error.code === 'vault_exists') return this.load();
      this.problem = 'The vault could not be created. Try again.';
      return null;
    }
    this.vaultId = vault.value.id;
    this.rootId = node_id;
    this.header = { bytes: made.value.header, etag: vault.value.etag };
    this.record?.forget();
    this.record?.store(made.value.known);
    if (session !== this.session) {
      // The person left the page meanwhile: the Worker is gone, and nobody would see the recovery key.
      this.phase = 'locked';
      return null;
    }
    this.recoveryKey = made.value.recoveryKey;
    this.phase = 'recovery';
    return null;
  }

  /**
   * When the answer is lost, what the server has decides: deleting the folder of a vault that was made would take the
   * account's only vault with it. Ends with a network error only when the server could not be asked either.
   */
  private async postVault(
    root: string,
    header: Uint8Array,
  ): Promise<{ ok: true; value: { id: string; etag: string } } | { ok: false; error: ApiError }> {
    const { api } = this.deps;
    const posted = await api.postVault({ root_node_id: root, header: toBase64(header) });
    if (posted.ok || posted.error.kind !== 'network') return posted;
    const vaults = await api.getVaults();
    if (!vaults.ok) return vaults;
    const made = vaults.value.items.find((vault) => vault.root_node_id === root);
    if (made === undefined) return { ok: false, error: { ...posted.error, kind: 'http' } };
    const read = await api.getVault(made.id);
    return read.ok ? { ok: true, value: { id: made.id, etag: read.value.etag } } : read;
  }

  recoveryKeySaved() {
    this.recoveryKey = null;
    this.recoveryReplaced = false;
    this.phase = 'open';
  }

  async unlock(secret: string, by: 'passphrase' | 'recovery') {
    this.problem = null;
    this.cutOff = 0;
    const { api, client } = this.deps;
    const header = await this.readHeader();
    if (header === null || this.vaultId === null) {
      this.problem = 'The vault could not be loaded. Try again.';
      return;
    }
    const known = this.record?.read() ?? null;
    const opened = await client.call('unlock', { header, secret, with: by, known });
    if (opened.ok) {
      this.record?.store(opened.value.known);
      this.phase = 'open';
      return;
    }
    const { code } = opened.failure;
    if (code === 'NotTheKnownVault' || code === 'HeaderRolledBack') {
      this.phase = 'replaced';
      return;
    }
    // Ids only; the answer changes nothing for the person.
    if (code === 'WrongPassphraseOrTampered') {
      if (this.shareId === null) await api.postVaultUnlockFailure(this.vaultId);
      else await api.postSharedVaultUnlockFailure(this.shareId);
    }
    this.problem =
      code === 'WrongPassphraseOrTampered' && by === 'recovery'
        ? 'This recovery key does not open the vault.'
        : failureText(opened.failure);
  }

  /** The person said that the vault is a new one, or that the server was restored from a backup. */
  acceptReplaced() {
    this.record?.forget();
    this.phase = 'locked';
  }

  /** `changedElsewhere`: another device was first. Its header stays; the newest one is read for the next attempt. */
  async changePassphrase(passphrase: string): Promise<HeaderEnd> {
    return (
      await this.nextHeader((header, known) =>
        this.deps.client.call('changePassphrase', { header, passphrase, known }),
      )
    ).end;
  }

  /** A new recovery key, shown once in the phase `recovery`; the old one opens no newer header. */
  async newRecoveryKey(passphrase: string): Promise<HeaderEnd> {
    const { session } = this;
    const { end, value } = await this.nextHeader((header, known) =>
      this.deps.client.call('newRecoveryKey', { header, passphrase, known }),
    );
    // A lock meanwhile ended the Worker; the key is not shown over a locked vault.
    if (value && session === this.session) {
      this.recoveryReplaced = true;
      this.recoveryKey = value.recoveryKey;
      this.phase = 'recovery';
    }
    return end;
  }

  /** The Worker makes the next header from the newest one; the server takes it only over that one. */
  private async nextHeader<T extends { header: Uint8Array; known: Uint8Array }>(
    make: (header: Uint8Array, known: Uint8Array | null) => Promise<VaultResult<T>>,
  ): Promise<{ end: HeaderEnd; value?: T }> {
    const { header, vaultId } = this;
    // Only the owner changes the header of a shared vault (ADR-021).
    if (header === null || vaultId === null || this.shareId !== null)
      return { end: { code: 'Closed' } };
    const made = await make(header.bytes, this.record?.read() ?? null);
    const reread = async () => ((await this.readHeader()) === null ? null : this.header);
    const { end, next } = await putNextHeader(made, {
      api: this.deps.api,
      vaultId,
      header,
      reread,
    });
    if (!next || !made.ok) return { end };
    this.header = next;
    this.record?.store(made.value.known);
    return { end, value: made.value };
  }

  /** Ends the Worker, and with it every key; what was not encrypted yet does not get into the vault. */
  lock() {
    this.session += 1;
    this.cutOff = this.jobs.filter(
      (job) => job.state === 'waiting' || job.state === 'encrypting',
    ).length;
    this.deps.client.end();
    this.waiting.length = 0;
    this.jobs = [];
    this.names.clear();
    this.recoveryKey = null;
    this.recoveryReplaced = false;
    this.problem = null;
    this.header = null;
    if (this.vaultId !== null) this.phase = 'locked';
  }

  /** Opens the names of these rows that are not open yet. */
  async openNames(nodes: NodeView[]) {
    const session = this.session;
    const fresh = nodes.filter((node) => !this.names.has(node.name));
    if (fresh.length === 0) return;
    const opened = await this.deps.client.call('openNames', {
      entries: fresh.map(({ name, kind }) => ({
        listed: name,
        kind: kind === 'file' ? 'file' : 'folder',
      })),
    });
    if (!opened.ok || session !== this.session) return;
    fresh.forEach((node, at) => this.names.set(node.name, opened.value[at] ?? null));
  }

  /** The rows whose names were tried, in the order of their names. */
  entriesOf(nodes: NodeView[]): VaultEntry[] {
    return sortEntries(
      nodes
        .filter((node) => this.names.has(node.name))
        .map((node) => ({ node, label: this.labelOf(node) })),
    );
  }

  labelOf(node: NodeView): string | null {
    const opened = this.names.get(node.name);
    return opened ? labelOf(opened, node.kind) : null;
  }

  /** The name without the server's suffix: what a rename starts from. */
  plainNameOf(node: NodeView): string {
    return this.names.get(node.name)?.name ?? '';
  }

  async sealFolderName(name: string) {
    return this.deps.client.call('sealFolderName', { name });
  }

  async sealNewName(node: NodeView, name: string) {
    const kind = node.kind === 'file' ? 'file' : 'folder';
    return this.deps.client.call('renameEntry', { listed: node.name, kind, name });
  }

  /** Encrypts the files one after the other and sends them. A file above the limit is refused before anything is sent. */
  addFiles(files: File[], parentId: string) {
    for (const file of files) {
      const job = this.addJob({ name: file.name, parentId, direction: 'in', size: file.size });
      if (file.size > this.maxBytes) this.fail(job, tooLargeText(this.maxBytes, file.size));
      else this.waiting.push({ job, file });
    }
    void this.pump();
  }

  /** Files that came while no folder of the vault was open, dropped on the page too early for example. */
  refuseFiles(files: File[]) {
    for (const { name, size } of files)
      this.fail(this.addJob({ name, parentId: '', direction: 'in', size }), NOT_OPEN_TEXT);
  }

  dismiss(id: string) {
    this.jobs = this.jobs.filter((job) => job.id !== id);
  }

  bytesDone(job: VaultJob): number {
    return job.uploadId === undefined ? job.bytesDone : this.deps.uploaded(job.uploadId);
  }

  /** A file that waits is dropped; one that is on its way is cancelled like any upload. */
  cancel(id: string) {
    const job = this.jobs.find((one) => one.id === id);
    if (job?.uploadId !== undefined) return this.deps.cancelUpload(job.uploadId);
    const at = this.waiting.findIndex((entry) => entry.job.id === id);
    if (at === -1) return;
    this.waiting.splice(at, 1);
    this.dismiss(id);
  }

  private async pump() {
    if (this.pumping) return;
    this.pumping = true;
    const sending = new SvelteSet<Promise<void>>();
    try {
      for (let next = this.waiting.shift(); next !== undefined; next = this.waiting.shift()) {
        const sent = (await this.encryptAndSend(next))?.sent;
        if (sent === undefined) continue;
        sending.add(sent);
        void sent.then(() => sending.delete(sent));
        while (
          sending.size >= MAX_SENDING ||
          (sending.size > 0 && next.file.size > this.maxBytes / 4)
        )
          await Promise.race(sending);
      }
    } finally {
      this.pumping = false;
    }
  }

  /** Ends when the file is encrypted, with the promise of its sending; null when it did not get that far. */
  private async encryptAndSend({ job, file }: Waiting): Promise<{ sent: Promise<void> } | null> {
    const session = this.session;
    job.state = 'encrypting';
    const sealed = await this.deps.client.callWithProgress(
      'encryptFile',
      { file, name: file.name, maxBytes: this.maxBytes, job: job.id },
      (done) => (job.bytesDone = done),
    );
    if (session !== this.session) return null;
    if (!sealed.ok) {
      this.fail(job, failureText(sealed.failure));
      return null;
    }
    const { content, name, envelope } = sealed.value;
    const clientMeta = JSON.parse(envelope) as Record<string, unknown>;
    const started = await this.deps.upload({
      content,
      name,
      clientMeta,
      parentId: job.parentId,
      shareId: this.shareId,
    });
    if (!started.ok) {
      this.fail(job, started.error.text);
      return null;
    }
    job.state = 'sending';
    job.uploadId = started.id;
    const sent = started.ended.then((end) => {
      if (end === 'done' || end === 'cancelled') this.dismiss(job.id);
      else this.fail(job, UPLOAD_ERROR_TEXT[end]);
    });
    return { sent };
  }

  /** Reads, checks and decrypts a file, then saves it. Nothing is saved when any part of it was altered. */
  async download(node: NodeView) {
    const { api, client, download } = this.deps;
    const label = this.labelOf(node);
    if (label === null || !node.current_revision) return;
    let sink: { kind: 'memory' } | { kind: 'picker'; handle: FileSystemFileHandle } = {
      kind: 'memory',
    };
    if (download.pickFile) {
      try {
        // Before any request: the browser opens the dialog only right after the click.
        sink = { kind: 'picker', handle: await download.pickFile(label) };
      } catch (cause) {
        if (cause instanceof DOMException && cause.name === 'AbortError') return;
        throw cause;
      }
    }
    const size = node.size ?? 0;
    const job = this.addJob({
      name: label,
      parentId: node.parent_id ?? '',
      direction: 'out',
      size,
    });
    job.state = 'decrypting';
    const { shareId } = this;
    const tree = shareId === null ? api : api.received(shareId);
    const revision = await tree.getRevision(node.current_revision);
    if (!revision.ok) return this.fail(job, failureText({ code: 'Network' }));
    const { revision_id: id, content_hash: hash, client_meta: meta } = revision.value;
    const saved = await client.callWithProgress(
      'decryptFile',
      {
        listed: node.name,
        envelope: JSON.stringify(meta ?? null),
        source: { kind: 'revision', id, shareId },
        size: revision.value.size,
        hash,
        sink,
        job: job.id,
      },
      (done) => (job.bytesDone = done),
    );
    if (!saved.ok) return this.fail(job, failureText(saved.failure));
    if (saved.value.file !== null) download.saveFile(new File([saved.value.file], label), label);
    this.dismiss(job.id);
  }

  private addJob(job: Pick<VaultJob, 'name' | 'parentId' | 'direction' | 'size'>): VaultJob {
    this.counter += 1;
    this.jobs.push({ ...job, id: `vault-${this.counter}`, state: 'waiting', bytesDone: 0 });
    // The proxy, not the object above: the page sees only changes made through it.
    return this.jobs[this.jobs.length - 1] as VaultJob;
  }

  private fail(job: VaultJob, text: string) {
    job.state = 'failed';
    job.error = text;
  }

  private refuse(failure: VaultFailure): null {
    this.problem = failureText(failure);
    return null;
  }

  /** The newest header, as the server has it. */
  private async readHeader(): Promise<Uint8Array | null> {
    if (this.vaultId === null) return null;
    const { api } = this.deps;
    const answer =
      this.shareId === null
        ? await api.getVault(this.vaultId)
        : await api.getSharedVault(this.shareId);
    if (!answer.ok) return null;
    this.header = { bytes: fromBase64(answer.value.header), etag: answer.value.etag };
    return this.header.bytes;
  }
}
