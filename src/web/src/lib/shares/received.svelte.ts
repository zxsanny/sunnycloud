import { api, type Api, type ReceivedShare } from '$lib/api';

type ReceivedApi = Pick<Api, 'getReceivedShares' | 'deleteReceivedShare'>;

/** What others share with the person. A new share is not pushed, so the pages read the list at every visit. */
export class ReceivedShares {
  items = $state<ReceivedShare[]>([]);
  status = $state<'loading' | 'ready' | 'failed'>('loading');

  constructor(private readonly api: ReceivedApi) {}

  /** The list of the last visit stays on the page until the new one is there. */
  async load() {
    const result = await this.api.getReceivedShares();
    if (result.ok) this.items = result.value.items;
    this.status = result.ok ? 'ready' : 'failed';
  }

  find(shareId: string | null): ReceivedShare | undefined {
    return this.items.find((share) => share.share_id === shareId);
  }

  /** The person gives up the access. False when the server did not do it: the share is still there. */
  async leave(shareId: string): Promise<boolean> {
    const result = await this.api.deleteReceivedShare(shareId);
    if (result.ok) this.items = this.items.filter((share) => share.share_id !== shareId);
    return result.ok;
  }
}

export const receivedShares = new ReceivedShares(api);

export const ACCESS_TEXT: Record<ReceivedShare['role'], string> = {
  viewer: 'Can view',
  editor: 'Can edit',
};
