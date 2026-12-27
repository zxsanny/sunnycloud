import { treeOf, type Api, type NodeView } from '$lib/api';
import type { DownloadFailure, LeftOut, LeftOutReason, ZipItem } from './protocol';
import { downloadFailureOf, Ended } from './verifiedRead';
import { FolderNames, fitsZip, safeName } from './zipNames';

const PAGE_SIZE = 200;
/** Waits before a request that found no server is made again; after the last one the zip is given up. */
const RETRY_AFTER_MS = [1000, 4000, 10_000];
/** What is about one item and leaves only that one out; any other failure ends the whole zip. */
const LEAVES_OUT: readonly DownloadFailure[] = [
  'HoldersOffline',
  'HashMismatch',
  'Forbidden',
  'NotFound',
];

export interface SourceDeps {
  api: Api;
  sleep?: (ms: number) => Promise<void>;
}

/** The items a zip is made of, and the job that makes it. */
interface Chosen {
  job: string;
  shareId: string | null;
  items: ZipItem[];
}
export type Found = { path: string; item: ZipItem };

/** The part of a node the zip needs, as plain data: the page's own nodes are proxies, which no Worker can be sent. */
export function zipItemOf(node: NodeView): ZipItem {
  const modified = Date.parse(node.client_mtime ?? node.updated_at);
  return {
    id: node.node_id,
    kind: node.kind === 'folder' ? 'folder' : 'file',
    name: node.name,
    size: node.size ?? 0,
    hash: node.content_hash ?? null,
    revision: node.current_revision ?? null,
    modified: Number.isNaN(modified) ? 0 : modified,
    vault: node.vault === true,
  };
}

/** What every maker of a zip needs: the jobs that run, and the files and folders below what was chosen. */
export class ZipSource {
  protected readonly running = new Set<string>();

  constructor(private readonly source: SourceDeps) {}

  /** True when the job is one of this engine's. */
  cancel(job: string): boolean {
    return this.running.delete(job);
  }

  /** Every folder and file below what was chosen, a folder before what is in it. `taken`: names at the top not to use. */
  protected async look(m: Chosen, leftOut: LeftOut[], taken = new FolderNames()): Promise<Found[]> {
    const found: Found[] = [];
    const take = (items: ZipItem[], parent: string, names = new FolderNames()) => {
      const folders: Found[] = [];
      for (const item of items) {
        const path = parent + names.free(safeName(item.name), item.kind);
        if (item.vault) leftOut.push({ path, reason: 'Vault' });
        else if (!fitsZip(path)) leftOut.push({ path, reason: 'PathTooLong' });
        else if (item.kind === 'folder') folders.push({ path, item });
        else found.push({ path, item });
      }
      return folders;
    };
    const folders = take(m.items, '', taken).reverse();
    for (let folder = folders.pop(); folder !== undefined; folder = folders.pop()) {
      const { path, item } = folder;
      const children = await this.leaveOutOr(() => this.children(m, item.id));
      if (typeof children === 'string') {
        leftOut.push({ path, reason: children });
        continue;
      }
      found.push(folder);
      folders.push(...take(children, `${path}/`).reverse());
    }
    return found;
  }

  private async children(m: Chosen, id: string): Promise<ZipItem[]> {
    const items: ZipItem[] = [];
    let after: string | null = null;
    do {
      const from: string | null = after;
      const page = await this.retried(m, async () => {
        const answer = await treeOf(this.source.api, m.shareId).getNodeChildren(
          id,
          from,
          PAGE_SIZE,
        );
        if (!answer.ok) throw new Ended(downloadFailureOf(answer.error));
        return answer.value;
      });
      items.push(...page.items.filter((node) => node.state === 'live').map(zipItemOf));
      after = page.next ?? null;
    } while (after !== null);
    return items;
  }

  protected async leaveOutOr<T>(work: () => Promise<T>): Promise<T | LeftOutReason> {
    try {
      return await work();
    } catch (cause) {
      if (cause instanceof Ended && LEAVES_OUT.includes(cause.reason))
        return cause.reason as LeftOutReason;
      throw cause;
    }
  }

  /** A lost connection is worth a few more tries: a zip of many files takes long, and nothing of it can be resumed. */
  protected async retried<T>(m: Chosen, work: () => Promise<T>): Promise<T> {
    for (const wait of [...RETRY_AFTER_MS, null]) {
      if (!this.running.has(m.job)) break;
      try {
        return await work();
      } catch (cause) {
        if (!(cause instanceof Ended) || cause.reason !== 'Network' || wait === null) throw cause;
      }
      await (this.source.sleep ?? pause)(wait);
    }
    throw new Ended('Cancelled');
  }
}

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
