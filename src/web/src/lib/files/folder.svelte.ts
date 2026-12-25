import {
  api,
  treeOf,
  type ApiError,
  type NodeView,
  type Result,
  type TreeApi,
  type UpdateNodeRequest,
} from '$lib/api';
import { previewKind, type ThumbState } from './preview';
import { Removals } from './removals';
import { compare, foldersAfter, insert } from './rows';

const PAGE_SIZE = 200;

/** `ended`: the folder of a share that cannot be read any more; see `FolderStore.endedBy`. */
export type FolderStatus = 'idle' | 'loading' | 'ready' | 'failed' | 'ended';
/** What the server said: the share is over, or (also when it does not tell) the folder is not in the share. */
export type EndedBy = 'share' | 'folder';

/**
 * The open folder as the server lists it. Rows come from three places and merge by node id: the REST first
 * load and its pages, the answer of a create, and the frames pushed over the realtime channel (a Change is a
 * row, a ThumbState a thumbnail state). `upsert`, `remove` and `setThumbState` are the entry points for all of
 * them; the rule is "the higher feed position (`seq`) wins", also for a row it removed while the folder is open. No
 * path is cached: every open reads the folder and its ancestors again.
 *
 * The folder is one of the person's own, or (with `shareId`) one that somebody shared with them: then every call goes
 * through the share, and the trail starts at the shared folder, the top of what the server shows.
 */
class FolderStore {
  status = $state<FolderStatus>('idle');
  folder = $state<NodeView | null>(null);
  /** The share the open folder is reached through; null for the person's own folders. */
  shareId = $state<string | null>(null);
  endedBy = $state<EndedBy>('folder');
  /** The top folder first, the open folder last. */
  trail = $state<NodeView[]>([]);
  items = $state<NodeView[]>([]);
  next = $state<string | null>(null);
  /** The folders that sort after the loaded rows, for the photo grid (`loadFolders`); null until they are read. */
  private ahead = $state<NodeView[] | null>(null);
  /** False when `ahead` was never read, or belongs to a listing that a reload replaced. */
  private foldersCurrent = $state(false);
  /** The `generation` whose folders are being read. */
  private foldersFor: number | null = null;
  loadingMore = $state(false);
  moreFailed = $state(false);
  /** How often a change was refused because the person may only view; the page then asks for its access again. */
  refusedChanges = $state(0);
  /** Thumbnail state by content hash. */
  thumbs = $state<Record<string, ThumbState>>({});

  private generation = 0;
  /**
   * Raised whenever the loaded pages are replaced (an open, or a reload that lands): a page answer asked for under
   * an older value belongs to a listing that no longer exists and is dropped, so no page is appended after a
   * replaced first page (no gap) and `loadingMore` never stays set for a request whose answer is ignored.
   */
  private paging = 0;
  private openedId: string | null = null;
  /** The calls for the open folder: the person's own tree, or the share. */
  tree: TreeApi = api;
  /** The rows that left the open folder: an older answer or frame does not bring them back. */
  private removedAt = new Removals();
  /** Page requests (`loadMore`, `reload`) and PATCHes this client sent whose answer has not landed yet. */
  private inFlight = 0;
  private opening: Promise<void> = Promise.resolve();
  private reloading = 0;
  /** The rows that frames brought while a reload was on its way: its page may be older than they are. */
  private meanwhile: NodeView[] = [];

  /** Opens a folder by id (of a share when `shareId` is given), or the account's root when `id` is null. */
  open(id: string | null, shareId: string | null = null): Promise<void> {
    const generation = (this.generation += 1);
    this.openedId = id;
    this.shareId = shareId;
    this.tree = treeOf(api, shareId);
    this.opening = this.load(id, generation);
    return this.opening;
  }

  private async load(id: string | null, generation: number) {
    this.status = 'loading';
    this.paging += 1;
    this.removedAt.clear();
    this.meanwhile = [];
    this.items = [];
    this.next = null;
    this.ahead = null;
    this.foldersCurrent = false;
    this.loadingMore = false;
    this.moreFailed = false;
    this.folder = null;
    this.trail = [];

    const node = await (id === null ? api.getNodesRoot() : this.tree.getNode(id));
    if (generation !== this.generation) return;
    if (!node.ok) {
      this.refused(node.error);
      return;
    }
    const folder = node.value;
    const page = await this.tree.getNodeChildren(folder.node_id, null, PAGE_SIZE);
    if (generation !== this.generation) return;
    if (!page.ok) {
      this.refused(page.error);
      return;
    }
    this.folder = folder;
    this.items = page.value.items.filter((item) => item.state === 'live');
    this.next = page.value.next;
    this.status = 'ready';
    void this.loadThumbStates(this.items);
    void this.loadTrail(folder, generation);
  }

  /** The open was refused. A share answers 404 for everything the person may not see (any more). */
  private refused(error: ApiError) {
    if (this.shareId !== null && error.status === 404) this.end('folder');
    else this.status = 'failed';
  }

  /** The open shared folder is not readable any more: nothing of it stays on the page. */
  end(by: EndedBy) {
    this.generation += 1;
    this.paging += 1;
    this.status = 'ended';
    this.endedBy = by;
    this.folder = null;
    this.trail = [];
    this.items = [];
    this.next = null;
    this.ahead = null;
    this.loadingMore = false;
    this.moreFailed = false;
  }

  /**
   * Reads the first page of the open folder again, in place (no skeleton), and drops the later pages. The realtime
   * client calls it after Hello, after a Reset and when the server starts to follow a shared folder. A folder whose
   * open failed or that ended is opened again. The removal memory is kept: a page row not newer than its row's removal
   * is dropped, as in `loadMore`. True when the listing is current.
   */
  async reload(): Promise<boolean> {
    await this.opening;
    if (this.status === 'idle') return true;
    if (this.status !== 'ready' || !this.folder) {
      await this.open(this.openedId, this.shareId);
      return this.isCurrent();
    }
    const generation = this.generation;
    const folder = this.folder;
    this.inFlight += 1;
    this.reloading += 1;
    try {
      const page = await this.tree.getNodeChildren(folder.node_id, null, PAGE_SIZE);
      if (generation !== this.generation) return true;
      if (!page.ok) {
        if (this.shareId === null || page.error.status !== 404) return false;
        this.end('folder');
        return true;
      }
      this.paging += 1;
      this.items = page.value.items.filter(
        (item) => item.state === 'live' && !this.removedAt.leftAfter(item),
      );
      this.next = page.value.next;
      if (this.ahead !== null) this.keepAhead(this.ahead);
      this.foldersCurrent = false;
      this.loadingMore = false;
      this.moreFailed = false;
      for (const node of this.meanwhile) this.place(node, false);
      void this.loadThumbStates(this.items);
      return true;
    } finally {
      this.reloading -= 1;
      if (this.reloading === 0) this.meanwhile = [];
      this.settle();
    }
  }

  private isCurrent(): boolean {
    return this.status === 'ready' || this.status === 'ended';
  }

  /** The next page by the cursor the server gave. */
  async loadMore() {
    const folder = this.folder;
    if (!folder || this.next === null || this.loadingMore) return;
    const paging = this.paging;
    this.loadingMore = true;
    this.moreFailed = false;
    this.inFlight += 1;
    try {
      const page = await this.tree.getNodeChildren(folder.node_id, this.next, PAGE_SIZE);
      if (paging !== this.paging) return;
      this.loadingMore = false;
      if (!page.ok) {
        this.moreFailed = true;
        return;
      }
      const known = new Set(this.items.map((item) => item.node_id));
      const ahead = new Map((this.ahead ?? []).map((item) => [item.node_id, item]));
      const fresh = page.value.items.filter(
        (item) =>
          item.state === 'live' &&
          !known.has(item.node_id) &&
          !this.removedAt.leftAfter(item) &&
          (ahead.get(item.node_id)?.seq ?? item.seq) <= item.seq,
      );
      this.items = [...this.items, ...fresh];
      this.next = page.value.next;
      // A folder that a frame renamed or changed after this page was read is newer than its row on the page.
      if (this.ahead !== null)
        for (const node of this.keepAhead(this.ahead)) insert(this.items, node);
      void this.loadThumbStates(fresh);
    } finally {
      this.settle();
    }
  }

  /** What the photo grid shows: the loaded rows, and all folders that sort after them. */
  get gridItems(): NodeView[] {
    return this.ahead === null ? this.items : [...this.items, ...this.ahead];
  }

  /** True when the grid can stand: every folder is known, or reading them failed and they come with their pages. */
  get foldersReady(): boolean {
    return this.next === null || this.ahead !== null;
  }

  /** True when the photo grid has to ask for the folders (`loadFolders`). */
  get foldersMissing(): boolean {
    return this.status === 'ready' && this.next !== null && !this.foldersCurrent;
  }

  /** The row of a node of the open folder, if the store holds one. */
  rowOf(nodeId: string): NodeView | undefined {
    const same = (item: NodeView) => item.node_id === nodeId;
    return this.items.find(same) ?? this.ahead?.find(same);
  }

  /**
   * Reads the folders that sort after the loaded rows, which the photo grid shows above the files from the start.
   * When that fails they arrive with their pages, until the next reload asks again.
   */
  async loadFolders() {
    const generation = this.generation;
    const folder = this.folder;
    if (!folder || !this.foldersMissing || this.foldersFor === generation) return;
    this.foldersFor = generation;
    this.inFlight += 1;
    this.reloading += 1;
    try {
      while (this.foldersMissing) {
        const paging = this.paging;
        const rows = await foldersAfter(
          this.tree,
          folder.node_id,
          this.next,
          () => paging === this.paging,
        );
        if (generation !== this.generation) return;
        // A reload replaced the listing meanwhile: its folders are read instead.
        if (paging !== this.paging) continue;
        this.keepAhead(
          rows.filter((item) => item.state === 'live' && !this.removedAt.leftAfter(item)),
        );
        this.foldersCurrent = true;
        for (const node of this.meanwhile) this.place(node, false);
      }
    } finally {
      if (this.foldersFor === generation) this.foldersFor = null;
      this.reloading -= 1;
      if (this.reloading === 0) this.meanwhile = [];
      this.settle();
    }
  }

  /**
   * Makes `ahead` the rows that are not loaded and sort after the last loaded one. Returns the others that are not
   * loaded either: they belong among the loaded rows.
   */
  private keepAhead(rows: NodeView[]): NodeView[] {
    const known = new Set(this.items.map((item) => item.node_id));
    const missing = rows.filter((item) => !known.has(item.node_id));
    const last = this.items[this.items.length - 1];
    const later = (item: NodeView) =>
      this.next !== null && last !== undefined && compare(item, last) > 0;
    this.ahead = missing.filter(later);
    return missing.filter((item) => !later(item));
  }

  /** Takes the row of a node out of the lists; false when none holds it. */
  private take(nodeId: string): boolean {
    for (const rows of [this.items, this.ahead ?? []]) {
      const at = rows.findIndex((item) => item.node_id === nodeId);
      if (at === -1) continue;
      rows.splice(at, 1);
      return true;
    }
    return false;
  }

  /**
   * Adds or replaces a row of the open folder. A row with a lower `seq` than the one held, or not newer than the
   * position at which the row left the folder, is stale and ignored; a tombstone, or a row whose parent is another
   * folder, removes the row; a new or renamed row goes to its sorted place, or, when it sorts after the last loaded one
   * while more pages follow, is left for paging to deliver (a folder also joins the folders of the grid).
   */
  upsert(node: NodeView) {
    if (this.reloading > 0) this.meanwhile.push(node);
    this.place(node, false);
  }

  /** `upsert` for a row; `answer` is true for a PATCH answer, which a delete this client made makes stale. */
  private place(node: NodeView, answer: boolean) {
    const folder = this.folder;
    if (!folder) return;
    if (node.state === 'tombstone' || node.parent_id !== folder.node_id) {
      this.remove(node.node_id, node.seq);
      return;
    }
    const at = this.items.findIndex((item) => item.node_id === node.node_id);
    const held = this.rowOf(node.node_id);
    if (held && node.seq < held.seq) return;
    if (!held && this.removedAt.leftAfter(node, answer)) return;
    this.removedAt.forget(node.node_id);
    if (held && at !== -1 && compare(node, held) === 0) {
      this.items[at] = node;
      this.expectPreview(node);
      return;
    }
    // New, or renamed: the row goes to its sorted place, or to paging.
    if (held) this.take(node.node_id);
    const last = this.items[this.items.length - 1];
    if (this.next !== null && last && compare(node, last) > 0) {
      if (node.kind === 'folder' && this.ahead !== null) insert(this.ahead, node);
      return;
    }
    insert(this.items, node);
    this.expectPreview(node);
  }

  /**
   * Takes a row out of the open folder and remembers the feed position it left at: `seq` when the caller knows it (a
   * pushed Change, a tombstone, a PATCH answer), else the held row's. A removal older than the held row is stale and
   * ignored. A removal of a node the store does not hold is remembered only while a request is in flight (see
   * `removedAt`), or when it moves an earlier removal of that node forward.
   */
  remove(nodeId: string, seq?: number) {
    const held = this.rowOf(nodeId);
    if (held) {
      if (seq !== undefined && seq < held.seq) return;
      this.removedAt.remember(nodeId, seq ?? held.seq, true);
      this.take(nodeId);
      return;
    }
    if (seq !== undefined && (this.inFlight > 0 || this.removedAt.has(nodeId)))
      this.removedAt.remember(nodeId, seq, false);
  }

  /** One request answered: once none is in flight, no older answer can arrive for a node the store did not hold. */
  private settle() {
    this.inFlight -= 1;
    if (this.inFlight === 0) this.removedAt.settle();
  }

  /** Seam for a pushed thumbnail-state frame (realtime, day 3); the REST first load uses it too. */
  setThumbState(contentHash: string, state: ThumbState) {
    this.thumbs[contentHash] = state;
  }

  /**
   * The preview state to show. A share has no route for the states: until one is pushed, the picture itself is asked
   * for, and `previewMissing` notes that there is none.
   */
  thumbOf(node: NodeView, shareId: string | null = this.shareId): ThumbState {
    const hash = node.content_hash;
    if (!hash || previewKind(node.media_type) === 'none') return 'none';
    return this.thumbs[hash] ?? (shareId === null ? 'pending' : 'ready');
  }

  /** A new listing of shared files asks again for the pictures that were missing the last time. */
  retryPreviews(nodes: NodeView[]) {
    for (const { content_hash: hash } of nodes)
      if (hash && this.thumbs[hash] === 'none') delete this.thumbs[hash];
  }

  /** The picture of a shared file did not load: the icon stands in for it until a frame says that it is ready. */
  previewMissing(node: NodeView) {
    if (node.content_hash) this.thumbs[node.content_hash] = 'none';
  }

  async createFolder(name: string): Promise<Result<NodeView>> {
    const parent = this.folder;
    if (!parent) throw new Error('createFolder needs an open folder');
    const created = await this.tree.postNode(parent.node_id, name);
    if (created.ok) this.upsert(created.value);
    return this.noted(created);
  }

  async deleteNode(node: NodeView): Promise<Result<unknown, ApiError>> {
    const base = node.kind === 'file' ? node.current_revision : null;
    const result = await this.tree.deleteNode(node.node_id, base);
    if (result.ok) {
      this.take(node.node_id);
      this.removedAt.remember(node.node_id, node.seq, true, true);
    }
    return this.noted(result);
  }

  private noted<R extends Result<unknown>>(result: R): R {
    if (!result.ok && this.shareId !== null && result.error.status === 403)
      this.refusedChanges += 1;
    return result;
  }

  /** Renames a row (`PATCH /nodes/{id}` with `name`); see `patchNode`. */
  renameNode(node: NodeView, name: string): Promise<Result<NodeView>> {
    return this.patchNode(node, { name });
  }

  /** Moves a row to another folder (`PATCH /nodes/{id}` with `parent_id`); see `patchNode`. */
  moveNode(node: NodeView, parentId: string): Promise<Result<NodeView>> {
    return this.patchNode(node, { parent_id: parentId });
  }

  /**
   * One `PATCH /nodes/{id}`. On success the row becomes the server's answer through `upsert`: it moves to its sorted
   * place if it is still in the open folder, leaves it if it moved (or to paging if it now sorts after the loaded
   * rows). A pushed Change of the same node with a higher `seq` that landed before the answer wins, also one that
   * took the row out of the folder, and a delete this client made (its marker in `removedAt`): the answer is stale and
   * the listing stays as it is. On a refusal the listing is not touched.
   */
  private async patchNode(node: NodeView, body: UpdateNodeRequest): Promise<Result<NodeView>> {
    this.inFlight += 1;
    try {
      const result = await this.tree.patchNode(node.node_id, body);
      if (result.ok) this.place(result.value, true);
      return this.noted(result);
    } finally {
      this.settle();
    }
  }

  /** A file that just appeared has no thumbnail yet; its state arrives as a pushed frame. */
  private expectPreview(node: NodeView) {
    const hash = node.content_hash;
    if (this.shareId !== null) return;
    if (hash && previewKind(node.media_type) !== 'none' && this.thumbs[hash] === undefined) {
      this.thumbs[hash] = 'pending';
    }
  }

  /**
   * One `POST /thumbnail-states` for the hashes of this folder whose preview is still pending: the realtime
   * client's catch-up after a reconnect (a ready flip during the gap is not replayed). Not a timer's call.
   */
  async refreshPendingThumbs() {
    if (this.shareId !== null) return;
    const generation = this.generation;
    const hashes = [
      ...new Set(
        this.items
          .map((item) => item.content_hash)
          .filter(
            (hash): hash is string => typeof hash === 'string' && this.thumbs[hash] === 'pending',
          ),
      ),
    ];
    if (hashes.length === 0) return;
    const answer = await api.postThumbnailStates(hashes);
    if (generation !== this.generation || !answer.ok) return;
    for (const hash of hashes) {
      const state = answer.value.states[hash];
      if (state && !this.pushedMeanwhile(hash)) this.thumbs[hash] = state;
    }
  }

  /** True when a frame brought the state while the REST answer was on its way: that answer may be older. */
  private pushedMeanwhile(hash: string): boolean {
    const state = this.thumbs[hash];
    return state !== undefined && state !== 'pending';
  }

  /** One `POST /thumbnail-states` for the previewable files of a page (a REST first load, not a poll). */
  private async loadThumbStates(rows: NodeView[]) {
    if (this.shareId !== null) {
      this.retryPreviews(rows);
      return;
    }
    const generation = this.generation;
    const hashes = [
      ...new Set(
        rows
          .filter((row) => row.kind === 'file' && previewKind(row.media_type) !== 'none')
          .map((row) => row.content_hash)
          .filter(
            (hash): hash is string => typeof hash === 'string' && this.thumbs[hash] === undefined,
          ),
      ),
    ];
    if (hashes.length === 0) return;
    const answer = await api.postThumbnailStates(hashes);
    if (generation !== this.generation) return;
    for (const hash of hashes) {
      if (this.pushedMeanwhile(hash)) continue;
      // A hash the server leaves out has no preview job: it shows the neutral icon.
      this.thumbs[hash] = answer.ok ? (answer.value.states[hash] ?? 'none') : 'none';
    }
  }

  private async loadTrail(folder: NodeView, generation: number) {
    const chain: NodeView[] = [folder];
    let parent = folder.parent_id;
    while (parent) {
      const node = await this.tree.getNode(parent);
      if (generation !== this.generation) return;
      if (!node.ok) break;
      chain.unshift(node.value);
      parent = node.value.parent_id;
    }
    this.trail = chain;
  }
}

export const folderStore = new FolderStore();

/** Test seam: how many removals the store remembers (to prove the memory stays bounded). */
export const removalMemorySizeForTests = () => folderStore['removedAt'].size;
