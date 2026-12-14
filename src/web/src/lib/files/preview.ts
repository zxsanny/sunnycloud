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

export const thumbnailUrl = (nodeId: string, size: 'small' | 'preview') =>
  `/api/v1/nodes/${encodeURIComponent(nodeId)}/thumbnail?size=${size}`;

export const contentUrl = (nodeId: string) => `/api/v1/nodes/${encodeURIComponent(nodeId)}/content`;

export type LightboxSource =
  | { kind: 'image'; url: string }
  | { kind: 'video'; urls: string[]; poster?: string }
  | { kind: 'none' };

export const transcodeUrl = (nodeId: string) =>
  `/api/v1/nodes/${encodeURIComponent(nodeId)}/transcode`;

/**
 * What the lightbox may show for a file. A video: the server's MP4, then the original when it is already MP4 or
 * WebM (a clip the server did not have to convert has no MP4 of its own), in the order to try them. An image:
 * a ready thumbnail (a server-made WebP), otherwise the original, but only one whose server media type is on the
 * allowlist. Nothing else is ever put in an image, frame or video element.
 */
export function lightboxSource(node: NodeView, thumb: ThumbState): LightboxSource {
  const kind = previewKind(node.media_type);
  if (kind === 'video') {
    const urls = [transcodeUrl(node.node_id)];
    if (renderMode(node.media_type) === 'inline') urls.push(contentUrl(node.node_id));
    // A video's poster is its `thumb`: no `preview` size exists for it.
    const poster = thumb === 'ready' ? thumbnailUrl(node.node_id, 'small') : undefined;
    return { kind: 'video', urls, poster };
  }
  if (thumb === 'ready' && kind === 'image') {
    return { kind: 'image', url: thumbnailUrl(node.node_id, 'preview') };
  }
  if (kind === 'image' && renderMode(node.media_type) === 'inline') {
    return { kind: 'image', url: contentUrl(node.node_id) };
  }
  return { kind: 'none' };
}
