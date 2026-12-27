import type { NodeView } from '$lib/api';

export type RowDialogKind = 'share' | 'rename' | 'move' | 'versions' | 'pack' | 'addToZip';

/**
 * The dialog a menu of the list opened, with the items it is about (only sharing, moving and zips take several). It is held here and drawn by `RowDialogs` at page level, not inside the row: the
 * list renders only a window of rows, and a row that scrolls out of it leaves the DOM; the open dialog, and what
 * the user typed in it, must not leave with it. `start`: the path to the folder a move dialog opens at.
 */
export const rowDialog = $state<{
  current: { kind: RowDialogKind; nodes: NodeView[]; start?: NodeView[] } | null;
}>({
  current: null,
});
