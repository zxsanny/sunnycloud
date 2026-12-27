import { api, type NodeView } from '$lib/api';
import { folderStore } from '$lib/files';
import { FolderPeople } from './folderPeople';
import { refusalText, rowRefusals } from './refusals.svelte';
import { rowDialog } from './rowDialog.svelte';

/**
 * Moves the items to a folder, one call per item; an item that is there already is skipped. A refusal stays next to its
 * row, and the rows that moved leave the listing. Answers the items that moved.
 */
export async function moveItems(nodes: NodeView[], targetId: string): Promise<NodeView[]> {
  const moved: NodeView[] = [];
  for (const node of nodes) {
    if (node.parent_id === targetId) continue;
    const result = await folderStore.moveNode(node, targetId);
    if (result.ok) {
      rowRefusals.clear(node.node_id);
      moved.push(node);
    } else {
      rowRefusals.set(node.node_id, refusalText('move', result.error));
    }
  }
  return moved;
}

/**
 * Moves rows of the open folder that were dropped on another folder; `trail` leads to it from the top. When people who
 * cannot see the rows now would see them there, or that could not be checked, the move dialog opens at the folder and
 * says so instead.
 */
export async function moveDropped(nodes: NodeView[], trail: NodeView[]): Promise<NodeView[]> {
  const from = folderStore.trail;
  const target = trail.at(-1);
  if (!target) return [];
  // Only the owner of a folder knows whom it is shared with.
  const gaining =
    folderStore.shareId === null ? await new FolderPeople(api).gaining(from, trail) : [];
  if (gaining?.length === 0) return moveItems(nodes, target.node_id);
  // Another folder was opened meanwhile: nothing moves without the question.
  if (folderStore.folder?.node_id === from.at(-1)?.node_id)
    rowDialog.current = { kind: 'move', nodes, start: trail };
  return [];
}
