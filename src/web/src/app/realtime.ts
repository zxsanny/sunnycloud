import { api, type ApiError, type NodeView } from '$lib/api';
import { folderStore } from '$lib/files';
import { notices } from '$lib/notices';
import {
  RealtimeClient,
  parseCursor,
  realtimeUrl,
  type ChangeFrame,
  type RealtimeOptions,
  type SharedUpdate,
} from '$lib/realtime';

/** The reasons of `SharedEnded` (realtime.md); any other one means that the folder is not in the share. */
const SHARE_OVER = 1;
const TOO_MANY_ITEMS = 3;

type RowFrame = Omit<Extract<SharedUpdate, { type: 'sharedChange' }>, 'type' | 'folderId'>;

/** The row of the open folder `parentId` that a pushed frame describes. */
function rowOf(frame: RowFrame, parentId: string): NodeView {
  const held = folderStore.items.find((item) => item.node_id === frame.nodeId);
  return {
    node_id: frame.nodeId,
    parent_id: parentId,
    kind: frame.nodeKind,
    name: frame.name,
    state: 'live',
    current_revision: frame.revisionId,
    size: frame.size === null ? null : Number(frame.size),
    content_hash: frame.contentHash,
    media_type: frame.mediaType,
    // The frame carries no timestamps: keep the ones the listing gave, or show none.
    client_mtime: held?.client_mtime ?? null,
    created_at: held?.created_at ?? '',
    updated_at: held?.updated_at ?? '',
    seq: Number(frame.seq),
  };
}

/**
 * A Change frame is the latest state of one node. It lands in the open folder when the node's parent is that folder;
 * a tombstone, or a node that moved to another folder, leaves it. The thumbnail state it carries goes to the same
 * place as a ThumbState frame. While a shared folder is open the person's own changes have nothing to update there.
 */
export function applyChange(frame: ChangeFrame) {
  const folder = folderStore.folder;
  if (folderStore.shareId !== null) return;
  if (frame.contentHash !== null) folderStore.setThumbState(frame.contentHash, frame.thumb);
  if (folder === null) return;
  if (frame.deleted || frame.parentId !== folder.node_id) {
    folderStore.remove(frame.nodeId, Number(frame.seq));
    return;
  }
  folderStore.upsert(rowOf(frame, folder.node_id));
}

/** What the server pushes about the shared folder on the page. */
export function applyShared(frame: SharedUpdate) {
  switch (frame.type) {
    case 'sharedChange':
      if (frame.contentHash !== null) folderStore.setThumbState(frame.contentHash, frame.thumb);
      folderStore.upsert(rowOf(frame, frame.folderId));
      break;
    case 'sharedGone':
      folderStore.remove(frame.nodeId, Number(frame.seq));
      break;
    case 'sharedThumb':
      folderStore.setThumbState(frame.contentHash, frame.state);
      break;
    case 'sharedEnded':
      if (frame.reason !== TOO_MANY_ITEMS) {
        folderStore.end(frame.reason === SHARE_OVER ? 'share' : 'folder');
        break;
      }
      notices.show({
        key: 'shared-without-live',
        variant: 'info',
        title: 'This folder has no live updates.',
        text: 'It holds too many items for them. Reload the page to see what changed.',
        dismissible: true,
      });
  }
}

const SESSION_ENDED: ApiError = {
  kind: 'http',
  status: 401,
  code: 'unauthenticated',
  title: null,
  reason: null,
  requestId: null,
  retryAfterSeconds: null,
  minVersion: null,
  updateUrl: null,
  needBlocks: null,
};

/** The session check of a socket that cannot get past the handshake: a 401 has already taken the app's 401 path. */
export async function checkSession(): Promise<'signed-out' | 'ok'> {
  const me = await api.getAccountsMe();
  return !me.ok && me.error.status === 401 ? 'signed-out' : 'ok';
}

/** The one client, wired to the folder store and the notices. Tests build their own with a socket of their own. */
export function createRealtime(socket?: RealtimeOptions['socket']) {
  return new RealtimeClient({
    url: realtimeUrl(globalThis.location),
    socket,
    handlers: {
      loadHead: async () => {
        const head = await api.getChangesHead();
        return head.ok ? parseCursor(head.value.cursor) : null;
      },
      loadListing: () => folderStore.reload(),
      refreshPendingThumbs: () => folderStore.refreshPendingThumbs(),
      onChange: applyChange,
      onThumbState: (hash, state) => folderStore.setThumbState(hash, state),
      onShared: applyShared,
      checkSession,
      onSignedOut: () => api.report(SESSION_ENDED),
      onProtocolError: () =>
        notices.show({
          key: 'realtime',
          variant: 'danger',
          title: 'Live updates stopped.',
          text: 'The page and the server disagree about a message. Reload the page.',
          action: 'reload',
        }),
      onUpgradeRequired: () =>
        notices.show({
          key: 'upgrade',
          variant: 'warning',
          title: 'A newer version of sunnycloud is required.',
          text: 'Reload the page to update the web app.',
          action: 'reload',
        }),
    },
  });
}

export const realtime = createRealtime();
