import type { NodeView } from '$lib/api';
import { renderMode } from './renderMode';

export type PreviewKind = 'image' | 'video' | 'none';
export type ThumbState = 'ready' | 'pending' | 'failed' | 'none';

/** Which kinds get a server-made thumbnail: images and videos. Everything else gets a neutral icon. */
export function previewKind(mediaType: string | null | undefined): PreviewKind {
  const base = (mediaType ?? '').split(';')[0]?.trim().toLowerCase() ?? '';
  if (base.startsWith('image/')) return 'image';
  if (base.startsWith('video/')) return 'video';
  return 'none';
}

/** Where the addresses of a tree start: the person's own, or the share that gives access to it. */
const treeUrl = (shareId: string | null) =>
  shareId === null ? '/api/v1' : `/api/v1/received-shares/${encodeURIComponent(shareId)}`;

const nodeUrl = (nodeId: string, shareId: string | null) =>
  `${treeUrl(shareId)}/nodes/${encodeURIComponent(nodeId)}`;

export const thumbnailUrl = (
  nodeId: string,
  size: 'small' | 'preview',
  shareId: string | null = null,
) => `${nodeUrl(nodeId, shareId)}/thumbnail?size=${size}`;

export const contentUrl = (nodeId: string, shareId: string | null = null) =>
  `${nodeUrl(nodeId, shareId)}/content`;

export const revisionContentUrl = (revisionId: string, shareId: string | null = null) =>
  `${treeUrl(shareId)}/revisions/${encodeURIComponent(revisionId)}/content`;

/** The page of a folder: one of the person's own, or one that is reached through a share. */
export const folderHref = (nodeId: string, shareId: string | null = null) =>
  shareId === null ? `/folders/${nodeId}` : `/shared/${shareId}/${nodeId}`;

/** The vault page: the person's own vault, or a vault reached through a share (ADR-021). */
export const vaultHref = (shareId: string | null = null) =>
  shareId === null ? '/vault' : `/shared/${encodeURIComponent(shareId)}/vault`;

export type LightboxSource =
  | { kind: 'image'; url: string }
  | { kind: 'video'; urls: string[]; poster?: string }
  | { kind: 'none' };

export const transcodeUrl = (nodeId: string, shareId: string | null = null) =>
  `${nodeUrl(nodeId, shareId)}/transcode`;

/**
 * What the lightbox may show for a file. A video: the server's MP4, then the original when it is already MP4 or
 * WebM (a clip the server did not have to convert has no MP4 of its own), in the order to try them. An image:
 * a ready thumbnail (a server-made WebP), otherwise the original, but only one whose server media type is on the
 * allowlist. Nothing else is ever put in an image, frame or video element.
 */
export function lightboxSource(
  node: NodeView,
  thumb: ThumbState,
  shareId: string | null = null,
): LightboxSource {
  const kind = previewKind(node.media_type);
  if (kind === 'video') {
    const urls = [transcodeUrl(node.node_id, shareId)];
    if (renderMode(node.media_type) === 'inline') urls.push(contentUrl(node.node_id, shareId));
    // A video's poster is its `thumb`: no `preview` size exists for it.
    const poster = thumb === 'ready' ? thumbnailUrl(node.node_id, 'small', shareId) : undefined;
    return { kind: 'video', urls, poster };
  }
  if (thumb === 'ready' && kind === 'image') {
    return { kind: 'image', url: thumbnailUrl(node.node_id, 'preview', shareId) };
  }
  if (kind === 'image' && renderMode(node.media_type) === 'inline') {
    return { kind: 'image', url: contentUrl(node.node_id, shareId) };
  }
  return { kind: 'none' };
}
