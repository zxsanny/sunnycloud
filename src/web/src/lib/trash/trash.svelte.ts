import { api, type Api, type Result, type TrashItem, type TrashRestored } from '$lib/api';

type TrashApi = Pick<
  Api,
  'getTrashItems' | 'postTrashRestoration' | 'deleteTrashItem' | 'deleteTrashItems'
>;

/** Items read per page; the server allows up to 1000. */
export const TRASH_PAGE_SIZE = 100;

/**
 * The person's trash (ADR-008): what they deleted and can still restore, newest first. Nothing in it is pushed, so
 * the page reads it at every visit. A restored or erased item leaves the list at once.
 */
export class Trash {
  items = $state<TrashItem[]>([]);
  status = $state<'loading' | 'ready' | 'failed'>('loading');
  next = $state<string | null>(null);

  constructor(private readonly api: TrashApi) {}

  /** The first page; the list of the last visit stays on the page until the new one is there. */
  async load() {
    const result = await this.api.getTrashItems(null, TRASH_PAGE_SIZE);
    if (result.ok) {
      this.items = result.value.items;
      this.next = result.value.next;
    }
    this.status = result.ok ? 'ready' : 'failed';
  }

  /** The next page, after the last item shown; an item the first page also had is not shown twice. */
  async more() {
    if (this.next === null) return;
    const result = await this.api.getTrashItems(this.next, TRASH_PAGE_SIZE);
    if (!result.ok) return;
    const known = this.items.map((item) => item.node_id);
    this.items = [
      ...this.items,
      ...result.value.items.filter((item) => !known.includes(item.node_id)),
    ];
    this.next = result.value.next;
  }

  async restore(id: string): Promise<Result<TrashRestored>> {
    const result = await this.api.postTrashRestoration(id);
    if (result.ok) this.drop(id);
    return result;
  }

  async erase(id: string): Promise<Result<void>> {
    const result = await this.api.deleteTrashItem(id);
    if (result.ok) this.drop(id);
    return result.ok ? { ok: true, value: undefined } : result;
  }

  /** Erases everything; the list is read again, since an item deleted meanwhile may have arrived. */
  async empty(): Promise<Result<number>> {
    const result = await this.api.deleteTrashItems();
    if (!result.ok) return result;
    await this.load();
    return { ok: true, value: result.value.erased };
  }

  private drop(id: string) {
    this.items = this.items.filter((item) => item.node_id !== id);
  }
}

export const trash = new Trash(api);
