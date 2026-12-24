import { api, treeOf, type FileVersion, type Result } from '$lib/api';

type VersionsApi = Parameters<typeof treeOf>[0];

/** Saves of one person this close to each other are one row: an open editor saves every few seconds. */
const ONE_SITTING_MS = 10 * 60 * 1000;

/** The versions of one sitting, newest first; the first stands for all of them. */
export type Sitting = [FileVersion, ...FileVersion[]];

/** Puts the saves of one person within ten minutes of the newest of them together. `versions` is newest first. */
export function foldVersions(versions: readonly FileVersion[]): Sitting[] {
  const sittings: Sitting[] = [];
  for (const version of versions) {
    const last = sittings.at(-1);
    const near =
      last !== undefined &&
      last[0].author?.account_id === version.author?.account_id &&
      last[0].through_upload_link === version.through_upload_link &&
      Date.parse(last[0].created_at) - Date.parse(version.created_at) <= ONE_SITTING_MS;
    if (near) last.push(version);
    else sittings.push([version]);
  }
  return sittings;
}

/** The version history of one file (ADR-026), read when it is opened. */
export class VersionHistory {
  current = $state<FileVersion | null>(null);
  earlier = $state<FileVersion[]>([]);
  next = $state<string | null>(null);
  status = $state<'loading' | 'ready' | 'failed'>('loading');

  constructor(
    private readonly nodeId: string,
    private readonly shareId: string | null,
    private readonly source: VersionsApi = api,
  ) {}

  private get tree() {
    return treeOf(this.source, this.shareId);
  }

  async load() {
    const result = await this.tree.getVersions(this.nodeId);
    if (result.ok) {
      this.current = result.value.current;
      this.earlier = result.value.earlier;
      this.next = result.value.next;
    }
    this.status = result.ok ? 'ready' : 'failed';
  }

  /** The versions older than the last one shown. False when they could not be read. */
  async more(): Promise<boolean> {
    if (this.next === null) return true;
    const result = await this.tree.getVersions(this.nodeId, this.next);
    if (!result.ok) return false;
    const known = this.earlier.map((version) => version.revision_id);
    this.earlier = [
      ...this.earlier,
      ...result.value.earlier.filter((version) => !known.includes(version.revision_id)),
    ];
    this.next = result.value.next;
    return true;
  }

  /** Makes the version the current one; the list is read again, since the replaced content is now in it. */
  async restore(revisionId: string): Promise<Result<void>> {
    const result = await this.tree.postVersionRestoration(this.nodeId, revisionId);
    if (!result.ok) return result;
    await this.load();
    return { ok: true, value: undefined };
  }
}
