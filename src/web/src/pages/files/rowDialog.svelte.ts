import type { NodeView } from '$lib/api';

export type RowDialogKind = 'share' | 'rename' | 'move';

/**
 * The dialog a row menu opened. It is held here and drawn by `RowDialogs` at page level, not inside the row: the
 * list renders only a window of rows, and a row that scrolls out of it leaves the DOM; the open dialog, and what
 * the user typed in it, must not leave with it.
 */
export const rowDialog = $state<{ current: { kind: RowDialogKind; node: NodeView } | null }>({
  current: null,
});
