import type { NodeView } from '$lib/api';
import type { SaveResult } from '$lib/transfer';
import type { DownloadSink } from '$lib/transfer/parts';
import type { VaultResult } from './client';
import type { VaultDeps } from './types';

export interface ReadFile {
  /** Null when it went to the place the person chose. */
  file: File | null;
  revisionId: string;
}

/** Reads, checks and decrypts what a file is now. Nothing is kept when any part of it was altered. */
export async function readFile(
  { api, client }: VaultDeps,
  shareId: string | null,
  node: NodeView,
  sink: DownloadSink,
  job: string,
  progress: (bytesDone: number) => void,
): Promise<VaultResult<ReadFile>> {
  const tree = shareId === null ? api : api.received(shareId);
  const revision = await tree.getRevision(node.current_revision ?? '');
  if (!revision.ok) return { ok: false, failure: { code: 'Network' } };
  const { revision_id: id, content_hash: hash, client_meta: meta, size } = revision.value;
  const envelope = JSON.stringify(meta ?? null);
  const source = { kind: 'revision', id, shareId } as const;
  const opened = await client.callWithProgress(
    'decryptFile',
    { listed: node.name, envelope, source, size, hash, sink, job },
    progress,
  );
  return opened.ok ? { ok: true, value: { file: opened.value.file, revisionId: id } } : opened;
}

/** The same whatever order the server gives its fields back in. */
const inOrder = (envelope: Record<string, unknown> | null | undefined) =>
  JSON.stringify(Object.entries(envelope ?? {}).sort(([a], [b]) => (a < b ? -1 : 1)));

/** A file of the open vault that is being edited on this page. */
export class OpenFile {
  /** The envelope of a save whose answer did not come: the server may have it all the same. */
  private unanswered: string | null = null;

  constructor(
    private readonly deps: VaultDeps,
    private readonly shareId: string | null,
    private readonly maxBytes: number,
    private readonly node: NodeView,
  ) {}

  /** The whole file as it is now; the row of a list can be older. */
  async read(): Promise<VaultResult<{ content: Blob; revisionId: string }>> {
    const node = await this.tree().getNode(this.node.node_id);
    if (!node.ok) return { ok: false, failure: { code: 'Network' } };
    const job = `read-${this.node.node_id}`;
    const sink = { kind: 'memory' } as const;
    const read = await readFile(this.deps, this.shareId, node.value, sink, job, () => undefined);
    if (!read.ok) return read;
    const { file, revisionId } = read.value;
    return { ok: true, value: { content: file ?? new Blob(), revisionId } };
  }

  /** Encrypts the content under a key of its own and stores it as the next version after `baseRevision`. */
  async save(
    content: Blob,
    baseRevision: string,
    signal: AbortSignal,
  ): Promise<VaultResult<SaveResult>> {
    const { client, save } = this.deps;
    const { name, node_id, parent_id } = this.node;
    const { maxBytes, shareId } = this;
    const sealed = await client.call('encryptVersion', { file: content, listed: name, maxBytes });
    if (!sealed.ok) return sealed;
    const landed = await this.landed();
    if (signal.aborted) return { ok: false, failure: { code: 'Closed' } };
    const clientMeta = JSON.parse(sealed.value.envelope) as Record<string, unknown>;
    const saved = await save(sealed.value.content, {
      // A file shared on its own has no folder to name; its revision says where the file goes.
      ...{ shareId, parentId: parent_id ?? node_id, name, clientMeta, signal },
      baseRevision: landed ?? baseRevision,
    });
    this.unanswered = saved.ok ? null : inOrder(clientMeta);
    return { ok: true, value: saved };
  }

  /**
   * The revision that the save before this one made although its answer was lost. Every save has a key of its own, so its
   * envelope tells it from what somebody else stored.
   */
  private async landed(): Promise<string | null> {
    if (this.unanswered === null) return null;
    const node = await this.tree().getNode(this.node.node_id);
    if (!node.ok) return null;
    const revision = await this.tree().getRevision(node.value.current_revision ?? '');
    if (!revision.ok) return null;
    const { client_meta: meta, revision_id: id } = revision.value;
    return inOrder(meta as Record<string, unknown> | null) === this.unanswered ? id : null;
  }

  private tree() {
    const { api } = this.deps;
    return this.shareId === null ? api : api.received(this.shareId);
  }
}
