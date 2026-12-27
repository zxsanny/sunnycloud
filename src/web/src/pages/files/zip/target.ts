import { api, treeOf, type ApiError, type NodeView } from '$lib/api';
import { folderStore } from '$lib/files';
import { savedName } from '$lib/transfer';

const MAX_TRIES = 50;

/** Makes a folder that nothing has been put into yet: a taken name gets a number. */
export async function makeNewFolder(
  parentId: string,
  shareId: string | null,
  name: string,
): Promise<{ ok: true; value: NodeView } | { ok: false; error: ApiError }> {
  for (let count = 1; ; count += 1) {
    const wanted = savedName(name, 'folder', count === 1 ? '' : ` (${count})`);
    const made = await treeOf(api, shareId).postNode(parentId, wanted);
    if (made.ok) {
      if (folderStore.folder?.node_id === parentId) folderStore.upsert(made.value);
      return made;
    }
    if (made.error.code !== 'name_conflict' || count === MAX_TRIES) return made;
  }
}
