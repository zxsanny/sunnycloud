import type { NodeView } from '$lib/api';

export type RowDialogKind = 'share' | 'rename' | 'move' | 'versions';

/**
 * The dialog a menu of the list opened, with the items it is about (only sharing and moving take several). It is held here and drawn by `RowDialogs` at page level, not inside the row: the
 * list renders only a window of rows, and a row that scrolls out of it leaves the DOM; the open dialog, and what
 * the user typed in it, must not leave with it.
 */
export const rowDialog = $state<{ current: { kind: RowDialogKind; nodes: NodeView[] } | null }>({
  current: null,
});
