import type { NodeView, TreeApi } from '$lib/api';
import { compareCodePoints, nameKey } from './names';

/** The most the server gives at once: the folders are read in as few requests as it allows. */
const FOLDERS_PAGE_SIZE = 1000;

/**
 * The order the server pages in: by name key alone, in code-point order (`ORDER BY n.name_key`), files and folders
 * mixed. Keys are unique per folder, so the node id only keeps the order stable for two names whose keys this browser
 * folds alike.
 */
export function compare(a: NodeView, b: NodeView): number {
  const byKey = compareCodePoints(nameKey(a.name), nameKey(b.name));
  if (byKey !== 0) return byKey;
  return compareCodePoints(a.node_id, b.node_id);
}

/** Puts a row at its sorted place. */
export function insert(rows: NodeView[], node: NodeView) {
  const place = rows.findIndex((item) => compare(node, item) < 0);
  rows.splice(place === -1 ? rows.length : place, 0, node);
}

/** Every folder after the cursor; what was read so far when a page fails or `wanted` says no. */
export async function foldersAfter(
  tree: TreeApi,
  folderId: string,
  after: string | null,
  wanted: () => boolean,
): Promise<NodeView[]> {
  const rows: NodeView[] = [];
  let cursor = after;
  while (cursor !== null) {
    const page = await tree.getNodeChildren(folderId, cursor, FOLDERS_PAGE_SIZE, 'folder');
    if (!page.ok || !wanted()) break;
    rows.push(...page.value.items);
    cursor = page.value.next;
  }
  return rows;
}
