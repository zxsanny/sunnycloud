import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import * as core from '$vault-wasm/vault_core';
import type { Api, ApiError, NodeView } from '$lib/api';
import type { Sink } from '$lib/transfer/parts';
import type { SaveResult, SaveTarget, SealedUpload, SealedUploadEnd } from '$lib/transfer';
import { VaultClient, type VaultWorkerLike } from '$lib/vault/client';
import { VaultEngine } from '$lib/vault/engine';
import { KnownRecord } from '$lib/vault/known';
import type { FromVault, Request } from '$lib/vault/protocol';
import { VaultStore } from '$lib/vault/vault.svelte';
import { fileHashOf } from './contentServer';
import { hex, wasm } from './wasm';

core.initSync({ module: readFileSync(join(process.cwd(), 'wasm/vault/vault_core_bg.wasm')) });

const ROOT = 'root';
const ok = <T>(value: T) => Promise.resolve({ ok: true as const, value });
const refused = (code: string, status = 409) =>
  Promise.resolve({
    ok: false as const,
    error: { kind: 'http', code, status, retryAfterSeconds: null } as ApiError,
  });

const lost = () =>
  Promise.resolve({
    ok: false as const,
    error: { kind: 'network', code: 'network', status: null, retryAfterSeconds: null } as ApiError,
  });

interface Content {
  meta: Record<string, unknown>;
  bytes: Uint8Array<ArrayBuffer>;
}

/** What a server keeps of a vault, in memory, with the routes the vault page calls. */
export class VaultServer {
  vaults: { id: string; root: string; header: string }[] = [];
  nodes: NodeView[] = [];
  contents = new Map<string, Content>();
  unlockFailures = 0;
  calls: string[] = [];
  fileLimit = 100 * 1024 * 1024;
  /** The server makes the vault, but its answer does not arrive. */
  loseAnswer = false;
  /** Shares of the vault's root with other people (ADR-021), and their failed unlocks. */
  shares: { share_id: string; role: 'viewer' | 'editor'; owner_name: string }[] = [];
  sharedUnlockFailures = 0;
  /** The share each revision and content read went through; null for the owner's own. */
  saves: SaveTarget[] = [];
  readsThrough: (string | null)[] = [];
  /** Pages of a folder hold at most this many items. */
  pageSize = 200;
  /** The next reads of content that find no server. */
  lostReads = 0;
  private counter = 0;

  /** The vault of a test that has one. */
  get vault() {
    return this.vaults[0] ?? null;
  }

  readonly api = {
    getServerLimits: () => ok({ vaultFileMax: this.fileLimit }),
    getNodesRoot: () => ok({ node_id: ROOT } as NodeView),
    getVaults: () => ok({ items: this.vaults.map(({ id, root }) => ({ id, root_node_id: root })) }),
    postNode: (parent: string, name: string) => ok(this.add(parent, name, 'folder')),
    deleteNode: (id: string) => {
      this.nodes = this.nodes.filter((node) => node.node_id !== id);
      return ok(undefined);
    },
    postVault: ({ root_node_id: root, header }: { root_node_id: string; header: string }) => {
      if (this.vaults.some((vault) => vault.root === root)) return refused('vault_exists');
      const vault = { id: this.id('vault'), root, header };
      this.vaults.push(vault);
      if (this.loseAnswer) return lost();
      return ok({ id: vault.id, etag: this.etag(vault) });
    },
    getVault: (id: string) => {
      const vault = this.vaults.find((each) => each.id === id);
      return vault
        ? ok({ header: vault.header, etag: this.etag(vault) })
        : refused('not_found', 404);
    },
    putVaultHeader: (id: string, header: string, etag: string) => {
      const vault = this.vaults.find((each) => each.id === id);
      if (!vault || etag !== this.etag(vault)) return refused('precondition_failed', 412);
      vault.header = header;
      return ok({ etag: this.etag(vault) });
    },
    postVaultUnlockFailure: () => {
      this.unlockFailures += 1;
      return ok(undefined);
    },
    getNode: (id: string) => {
      const node = this.nodes.find((each) => each.node_id === id);
      return node ? ok(node) : refused('not_found', 404);
    },
    /** The trash restores the vault's folder when it was deleted on its own (`trashRoot`). */
    postTrashRestoration: (id: string) => {
      const node = this.nodes.find((each) => each.node_id === id);
      if (node?.state !== 'tombstone') return refused('not_found', 404);
      node.state = 'live';
      return ok({
        node_id: id,
        parent_id: node.parent_id,
        name: node.name,
        placement: 'original',
        nodes: 1,
      });
    },
    getRevision: (id: string) => this.revision(id, null),
    getNodeChildren: (id: string, after: string | null = null, limit = 200) =>
      this.children(id, after, limit),
    received: (shareId: string) => ({
      getNode: (id: string) => this.api.getNode(id),
      getNodeChildren: (id: string, after: string | null = null, limit = 200) =>
        this.shares.some((share) => share.share_id === shareId)
          ? this.children(id, after, limit)
          : refused('not_found', 404),
      getRevision: (id: string) =>
        this.shares.some((share) => share.share_id === shareId)
          ? this.revision(id, shareId)
          : refused('not_found', 404),
    }),
    getReceivedShares: () =>
      ok({
        items: this.shares.map((share) => ({ ...share, item: { name: 'Family', vault: true } })),
      }),
    getSharedVault: (shareId: string) =>
      this.vault && this.shares.some((share) => share.share_id === shareId)
        ? ok({
            id: this.vault.id,
            root_node_id: this.vault.root,
            header: this.vault.header,
            etag: this.etag(this.vault),
          })
        : refused('not_found', 404),
    postSharedVaultUnlockFailure: () => {
      this.sharedUnlockFailures += 1;
      return ok(undefined);
    },
    getContentRange: (
      route: { id: string; shareId?: string | null },
      start: number,
      end: number,
    ) => {
      this.readsThrough.push(route.shareId ?? null);
      if (this.lostReads > 0) {
        this.lostReads -= 1;
        return lost();
      }
      const { bytes } = this.contents.get(route.id) as Content;
      return ok({ status: 206, body: new Response(bytes.slice(start, end + 1)).body });
    },
  };

  private children(id: string, after: string | null, limit: number) {
    const all = this.nodes.filter((node) => node.parent_id === id);
    const from = after === null ? 0 : Number(after);
    const to = from + Math.min(limit, this.pageSize);
    return ok({ items: all.slice(from, to), next: to < all.length ? String(to) : null });
  }

  private revision(id: string, shareId: string | null) {
    this.readsThrough.push(shareId);
    if (!this.contents.has(id)) return refused('not_found', 404);
    const { meta, bytes } = this.contents.get(id) as Content;
    const content_hash = fileHashOf(bytes);
    return ok({ revision_id: id, size: bytes.length, content_hash, client_meta: meta });
  }

  /** The vault's folder deleted, as the Files page does: it waits in the trash. */
  trashRoot() {
    const root = this.nodes.find((node) => node.node_id === this.vault?.root);
    if (root) root.state = 'tombstone';
  }

  /** What an upload leaves on the server. */
  async upload({ content, name, clientMeta, parentId }: SealedUpload): Promise<NodeView> {
    const bytes = new Uint8Array(await content.arrayBuffer());
    const node = this.add(parentId, name, 'file');
    node.current_revision = this.id('revision');
    node.size = bytes.length;
    this.contents.set(node.current_revision, { meta: clientMeta, bytes });
    return node;
  }

  /** The next version of a file, as the server stores it. */
  async save(content: Blob, target: SaveTarget): Promise<SaveResult> {
    this.saves.push(target);
    const node = this.nodes.find((one) => one.current_revision === target.baseRevision);
    if (!node) return { ok: false, error: { code: 'Failed', text: '' } };
    const bytes = new Uint8Array(await content.arrayBuffer());
    node.current_revision = this.id('revision');
    this.contents.set(node.current_revision, { meta: target.clientMeta ?? {}, bytes });
    if (this.loseAnswer) return { ok: false, error: { code: 'Network', text: '' } };
    const { node_id: nodeId, current_revision: revisionId } = node;
    return { ok: true, value: { nodeId, revisionId, conflictCopy: false } };
  }

  contentOf(node: NodeView): Content {
    return this.contents.get(node.current_revision ?? '') as Content;
  }

  private add(parent_id: string, name: string, kind: 'file' | 'folder'): NodeView {
    const node = {
      node_id: this.id(kind),
      parent_id,
      name,
      kind,
      state: 'live',
      seq: 1,
      updated_at: '2026-12-20T10:30:00Z',
    } as NodeView;
    this.nodes.push(node);
    return node;
  }

  private id(what: string): string {
    this.counter += 1;
    return `${what}-${this.counter}`;
  }

  private etag({ header }: { header: string }): string {
    return `"${hex(wasm.hash_block(new TextEncoder().encode(header)))}"`;
  }
}

/** A save dialog and the file chosen in it. */
export interface SaveDialog {
  pick: (name: string) => Promise<FileSystemFileHandle>;
  open: () => Promise<Sink>;
}

/** One browser: its page, the vault Worker's engine run in this process, and its storage. */
export function browser(
  server: VaultServer,
  storage: Storage = localStorage,
  accountId = 'account-1',
  dialog?: SaveDialog,
) {
  const saved: { name: string; file: File }[] = [];
  const workers: { asked: Request[]; ended: boolean }[] = [];
  const api = server.api as unknown as Api;
  const connect = (): VaultWorkerLike => {
    const log = { asked: [] as Request[], ended: false };
    workers.push(log);
    const post = (data: FromVault) => {
      if (!log.ended) worker.onmessage?.({ data });
    };
    const openSink = () =>
      dialog ? dialog.open() : Promise.reject(new Error('no save dialog in this test'));
    const engine = new VaultEngine({ core, wasm, api, post, openSink });
    const worker: VaultWorkerLike = {
      onmessage: null,
      onerror: null,
      terminate: () => (log.ended = true),
      postMessage(request) {
        log.asked.push(request);
        void engine.handle(request);
      },
    };
    queueMicrotask(() => post({ type: 'ready' }));
    return worker;
  };
  const uploads: SealedUpload[] = [];
  const store = new VaultStore({
    api,
    client: new VaultClient(connect),
    accountId: () => Promise.resolve(accountId),
    record: (account, vaultId, shared) => new KnownRecord(account, storage, vaultId, shared),
    async upload(file) {
      uploads.push(file);
      await server.upload(file);
      return { ok: true, id: 'up-1', ended: Promise.resolve<SealedUploadEnd>('done') };
    },
    save: (content, target) => server.save(content, target),
    cancelUpload: () => {},
    uploaded: () => 0,
    pause: () => Promise.resolve(),
    download: {
      pickFile: dialog?.pick,
      opfsVerified: () => false,
      freeStorage: () => Promise.resolve(null),
      saveFile: (file, name) => saved.push({ name, file: file as File }),
    },
  });
  return { store, saved, workers, uploads };
}

/** A `Storage` of its own, for a second browser. */
export function freshStorage(): Storage {
  const items = new Map<string, string>();
  return {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => void items.set(key, value),
    removeItem: (key: string) => void items.delete(key),
    key: (at: number) => [...items.keys()][at] ?? null,
    get length() {
      return items.size;
    },
  } as Storage;
}
