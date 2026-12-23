import { treeOf, type ApiError, type NodeView } from '$lib/api';
import { FolderNames, fitsZip, safeName, savedName, type DownloadEnv } from '$lib/transfer';
import { labelOf } from './names';
import type { VaultFailure } from './protocol';
import { failureText, leftOutText } from './texts';
import type { VaultDeps } from './types';

const PAGE_SIZE = 200;
/** As many files at a time as the transfers have lanes. */
const LANES = 4;
/** Waits before a request that found no server is tried again; after the last one the download ends. */
const RETRY_AFTER_MS = [1000, 4000, 10_000];
/** What ends the whole download; any other failure leaves out the one file it is about. */
const ENDS_ALL = ['Network', 'Forbidden', 'SaveFailed', 'Closed', 'WorkerFailed', 'OutOfMemory'];

/** The download of a whole vault as one zip, as the page shows it. */
export interface ZipRun {
  name: string;
  phase: 'looking' | 'running' | 'saved' | 'failed';
  bytesDone: number;
  size: number;
  filesDone: number;
  files: number;
  /** What is not in the zip, and why. */
  leftOut: { path: string; reason: string }[];
  error?: string;
}

/** The open vault. */
export interface ZipSource {
  rootId: string;
  shareId: string | null;
  name: string;
}

type Deps = Pick<VaultDeps, 'api' | 'client' | 'pause'> & { download: DownloadEnv };
type Found = { node: NodeView; path: string };

class Failed extends Error {
  constructor(readonly failure: VaultFailure) {
    super(failure.code);
  }
}
/** The person or the lock ended the download: nothing is left to say. */
class Gone extends Error {}

const modifiedOf = (node: NodeView) => {
  const at = Date.parse(node.client_mtime ?? node.updated_at);
  return Number.isNaN(at) ? 0 : at;
};

/** Downloads every file of the open vault, decrypts them in the Worker and saves them as one zip. */
export class ZipDownload {
  run = $state<ZipRun | null>(null);
  private counter = 0;
  /** The file from the save dialog, until the zip in it is finished. */
  private chosen: FileSystemFileHandle | null = null;

  constructor(private readonly deps: Deps) {}

  get active(): boolean {
    return this.run?.phase === 'looking' || this.run?.phase === 'running';
  }

  async start(source: ZipSource) {
    if (this.active) return;
    const { download, client } = this.deps;
    const name = savedName(`${safeName(source.name)}.zip`, 'file');
    // Before the dialog: a second click must not open another one.
    this.run = {
      name,
      phase: 'looking',
      bytesDone: 0,
      size: 0,
      filesDone: 0,
      files: 0,
      leftOut: [],
    };
    // The proxy, not the object above: the page sees only changes made through it.
    const { run } = this;
    let handle: FileSystemFileHandle | null = null;
    if (download.pickFile) {
      try {
        // Before any request: the browser opens the dialog only right after the click.
        handle = await download.pickFile(name);
      } catch (cause) {
        if (this.run === run) this.run = null;
        if (cause instanceof DOMException && cause.name === 'AbortError') return;
        throw cause;
      }
    }
    if (this.run !== run) return;
    this.chosen = handle;
    try {
      const file = await this.make(run, source, handle);
      this.chosen = null;
      if (file !== null) download.saveFile(new File([file], name), name);
      run.phase = 'saved';
    } catch (cause) {
      if (cause instanceof Gone || this.run !== run) return;
      if (!(cause instanceof Failed)) throw cause;
      run.phase = 'failed';
      run.error = failureText(cause.failure);
      this.chosen = null;
      await client.call('zipAbort', {});
    }
  }

  /** Nothing of an unfinished zip is kept. */
  async cancel() {
    if (!this.active) return;
    this.run = null;
    this.chosen = null;
    await this.deps.client.call('zipAbort', {});
  }

  dismiss() {
    if (!this.active) this.run = null;
  }

  /** The vault was locked: its Worker is gone, and with it the zip. True when a download was cut off. */
  end(): boolean {
    const { active, chosen } = this;
    this.run = null;
    this.chosen = null;
    if (active && chosen !== null) void removeEmpty(chosen);
    return active;
  }

  private async make(run: ZipRun, source: ZipSource, handle: FileSystemFileHandle | null) {
    await this.ask(run, () =>
      this.deps.client.call('zipOpen', {
        sink: handle === null ? { kind: 'memory' } : { kind: 'picker', handle },
      }),
    );
    const files = await this.look(run, source);
    run.phase = 'running';
    const next = files.values();
    const lane = async () => {
      for (const found of next) await this.addFile(run, source.shareId, found);
    };
    await Promise.all(Array.from({ length: LANES }, lane));
    return (await this.ask(run, () => this.deps.client.call('zipFinish', {}))).file;
  }

  /** Reads every folder to its end, puts the folders into the zip and returns the files. */
  private async look(run: ZipRun, { rootId, shareId }: ZipSource): Promise<Found[]> {
    const files: Found[] = [];
    const folders: { id: string; path: string; node: NodeView | null }[] = [
      { id: rootId, path: '', node: null },
    ];
    for (let folder = folders.pop(); folder !== undefined; folder = folders.pop()) {
      const names = new FolderNames();
      let children: Awaited<ReturnType<typeof this.children>>;
      try {
        children = await this.children(run, folder.id, shareId);
      } catch (cause) {
        if (!(cause instanceof Failed) || cause.failure.code !== 'NotFound') throw cause;
        if (shareId !== null) await this.stillShared(run, shareId);
        // Deleted since its parent was read; without the vault's own folder there is nothing to save.
        if (folder.node === null) throw cause;
        this.leaveOut(run, folder.path, folder.node, 'NotFound');
        continue;
      }
      for (const { node, label } of children) {
        if (label === null) {
          this.leaveOut(run, folder.path, node, 'NameRejected');
          continue;
        }
        const path = folder.path + names.free(safeName(label), node.kind);
        if (!fitsZip(path)) this.leaveOut(run, path, node, 'PathTooLong');
        else if (node.kind === 'folder') {
          const modified = modifiedOf(node);
          await this.ask(run, () => this.deps.client.call('zipFolder', { path, modified }));
          folders.push({ id: node.node_id, path: `${path}/`, node });
        } else {
          files.push({ node, path });
          run.files += 1;
          run.size += node.size ?? 0;
        }
      }
    }
    return files;
  }

  private async children(run: ZipRun, id: string, shareId: string | null) {
    const nodes: NodeView[] = [];
    let after: string | null = null;
    do {
      const from = after;
      const page = await this.ask(run, async () => {
        const answer = await treeOf(this.deps.api, shareId).getNodeChildren(id, from, PAGE_SIZE);
        return answer.ok
          ? answer
          : { ok: false as const, failure: { code: failureCode(answer.error) } };
      });
      nodes.push(...page.items.filter((node) => node.state === 'live'));
      after = page.next ?? null;
    } while (after !== null);
    const entries = nodes.map(({ name, kind }) => ({ listed: name, kind }));
    const names = await this.ask(run, () => this.deps.client.call('openNames', { entries }));
    return nodes.map((node, at) => {
      const opened = names[at];
      return { node, label: opened ? labelOf(opened, node.kind) : null };
    });
  }

  private async addFile(run: ZipRun, shareId: string | null, { node, path }: Found) {
    const { api, client } = this.deps;
    let seen = 0;
    const count = (bytes: number) => {
      run.bytesDone += bytes - seen;
      seen = bytes;
    };
    try {
      await this.ask(run, async () => {
        count(0);
        const revision = await treeOf(api, shareId).getRevision(node.current_revision ?? '');
        if (!revision.ok)
          return { ok: false as const, failure: { code: failureCode(revision.error) } };
        const { revision_id: id, size, content_hash: hash, client_meta: meta } = revision.value;
        this.counter += 1;
        return client.callWithProgress(
          'zipFile',
          {
            path,
            modified: modifiedOf(node),
            listed: node.name,
            envelope: JSON.stringify(meta ?? null),
            source: { kind: 'revision', id, shareId },
            size,
            hash,
            job: `zip-${this.counter}`,
          },
          (done) => {
            if (this.run === run) count(done);
          },
        );
      });
      count(node.size ?? 0);
      run.filesDone += 1;
    } catch (cause) {
      if (!(cause instanceof Failed) || ENDS_ALL.includes(cause.failure.code)) throw cause;
      // In a share every file is "not found" once the share has ended.
      if (cause.failure.code === 'NotFound' && shareId !== null)
        await this.stillShared(run, shareId);
      count(0);
      run.files -= 1;
      run.size -= node.size ?? 0;
      this.leaveOut(run, path, node, cause.failure.code);
    }
  }

  private async stillShared(run: ZipRun, shareId: string) {
    const vault = await this.deps.api.getSharedVault(shareId);
    if (this.run !== run) throw new Gone();
    if (!vault.ok && vault.error.status === 404) throw new Failed({ code: 'ShareEnded' });
  }

  private leaveOut(run: ZipRun, path: string, node: NodeView, code: string) {
    const what = node.kind === 'folder' ? 'A folder' : 'A file';
    const shown = path.replace(/\/$/, '');
    run.leftOut.push({
      path: code === 'NameRejected' ? `${what} in ${shown || 'the vault'}` : shown,
      reason: leftOutText(code),
    });
  }

  /** The value, or an error that says how the download goes on. A lost connection is tried again a few times. */
  private async ask<T>(
    run: ZipRun,
    call: () => Promise<{ ok: true; value: T } | { ok: false; failure: VaultFailure }>,
  ): Promise<T> {
    for (const wait of [...RETRY_AFTER_MS, null]) {
      // Another lane may have ended the download.
      if (this.run !== run || run.phase === 'failed') throw new Gone();
      const answer = await call();
      if (this.run !== run) throw new Gone();
      if (answer.ok) return answer.value;
      if (answer.failure.code !== 'Network' || wait === null) throw new Failed(answer.failure);
      await (this.deps.pause ?? pause)(wait);
    }
    throw new Gone();
  }
}

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** Everything but a refusal is worth another try: no connection, or a server that is busy or restarting. */
function failureCode({ status }: ApiError): string {
  if (status === 404) return 'NotFound';
  return status === 401 || status === 403 ? 'Forbidden' : 'Network';
}

/** The save dialog made an empty file. One that had content before the download still has it, and stays. */
async function removeEmpty(handle: FileSystemFileHandle) {
  try {
    const removable = handle as FileSystemFileHandle & { remove?: () => Promise<void> };
    if ((await handle.getFile()).size === 0) await removable.remove?.();
  } catch (cause) {
    console.warn('The empty file of the cut-off zip could not be removed.', cause);
  }
}
