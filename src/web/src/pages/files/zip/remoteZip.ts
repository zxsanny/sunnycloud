import type { NodeView } from '$lib/api';
import type { RemoteZip } from '$lib/transfer';

/** The version of the zip that is listed now: all that is read of it is of one version. */
export const remoteZip = (node: NodeView, shareId: string | null): RemoteZip => ({
  source: { kind: 'revision', id: node.current_revision ?? '', shareId },
  size: node.size ?? 0,
  hash: node.content_hash ?? '',
});
