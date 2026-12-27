import type { NodeView } from '$lib/api';
import { folderStore, isZip, lightboxSource, opensInEditor } from '$lib/files';
import { receivedShares } from '$lib/shares';

/** Whether the person may change files reached through `shareId` (null: their own). */
export const canEdit = (shareId: string | null) =>
  shareId === null || receivedShares.find(shareId)?.role === 'editor';

/** A click on the file shows it on the page; any other file is downloaded. */
export function opensHere(node: NodeView, shareId: string | null): boolean {
  if (isZip(node)) return true;
  // The viewer goes by the server's media type and thumbnail; only the text editor goes by the name.
  const shown = lightboxSource(node, folderStore.thumbOf(node, shareId), shareId);
  return shown.kind !== 'none' || (opensInEditor(node) && canEdit(shareId));
}
