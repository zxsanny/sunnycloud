import type { Api, NodeView, ReceivedShare } from '$lib/api';

type ListApi = Pick<Api, 'getVaults' | 'getNode' | 'getReceivedShares'>;

/** One of the person's own vaults. `trashed`: its folder waits in the Trash. */
export interface OwnVault {
  id: string;
  folder: NodeView;
  trashed: boolean;
}

/** The Vaults page: the person's own vaults, oldest first, and those that others share with them (ADR-021). */
export class VaultList {
  own = $state<OwnVault[]>([]);
  shared = $state<ReceivedShare[]>([]);
  status = $state<'loading' | 'ready' | 'failed'>('loading');

  constructor(private readonly api: ListApi) {}

  /** The list of the last visit stays on the page until the new one is there. */
  async load() {
    const [vaults, received] = await Promise.all([
      this.api.getVaults(),
      this.api.getReceivedShares(),
    ]);
    if (!vaults.ok || !received.ok) {
      this.status = 'failed';
      return;
    }
    const folders = await Promise.all(
      vaults.value.items.map(async ({ id, root_node_id: root }) => ({
        id,
        folder: await this.api.getNode(root),
      })),
    );
    const own: OwnVault[] = [];
    for (const { id, folder } of folders) {
      if (folder.ok) {
        own.push({ id, folder: folder.value, trashed: folder.value.state === 'tombstone' });
      } else if (folder.error.status !== 404) {
        this.status = 'failed';
        return;
      }
      // A 404: the vault was erased for good between the two answers.
    }
    this.own = own;
    this.shared = received.value.items.filter((share) => share.item.vault === true);
    this.status = 'ready';
  }
}
