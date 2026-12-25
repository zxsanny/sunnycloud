import type { Client } from 'openapi-fetch';
import type { Result } from './errors';
import type { components, paths } from './generated/schema';

type Schemas = components['schemas'];

export interface Raw<T> {
  data?: T;
  error?: unknown;
  response: Response;
}
export type Send = <T>(run: () => Promise<Raw<T>>) => Promise<Result<T>>;

/** The paths of a person's own tree that exist with the same parameters for an item somebody shared with them. */
type TreePath = {
  [P in keyof paths]: P extends `/api/v1${infer Rest}`
    ? `/api/v1/received-shares/{share_id}${Rest}` extends keyof paths
      ? P
      : never
    : never;
}[keyof paths];

/** Puts a path of the own tree under the prefix of a share; with null it stays as it is. */
export function pathsOf(shareId: string | null) {
  return <P extends TreePath>(path: P): P =>
    shareId === null
      ? path
      : (path.replace('/api/v1', `/api/v1/received-shares/${encodeURIComponent(shareId)}`) as P);
}

/** Raw bytes as the request body: the generated type says string, the serializer passes bytes through. */
const bytes = { bodySerializer: (body: unknown) => body as BodyInit };
const octets = { 'Content-Type': 'application/octet-stream' };

/** The calls on files and folders: of the caller's own tree, or of the item of a share (contract user_shares.md). */
export function treeCalls(client: Client<paths>, send: Send, shareId: string | null) {
  const at = pathsOf(shareId);
  return {
    getNode: (id: string) =>
      send(() => client.GET(at('/api/v1/nodes/{id}'), { params: { path: { id } } })),
    getRevision: (id: string) =>
      send(() => client.GET(at('/api/v1/revisions/{id}'), { params: { path: { id } } })),
    getNodeChildren: (id: string, after?: string | null, limit?: number, kind?: 'folder') =>
      send(() =>
        client.GET(at('/api/v1/nodes/{id}/children'), {
          params: { path: { id }, query: { after: after ?? undefined, limit, kind } },
        }),
      ),
    /** The current version of a file and the earlier ones still kept, newest first (ADR-026). */
    getVersions: (nodeId: string, after?: string | null) =>
      send(() =>
        client.GET(at('/api/v1/nodes/{node_id}/versions'), {
          params: { path: { node_id: nodeId }, query: { after: after ?? undefined } },
        }),
      ),
    postVersionRestoration: (nodeId: string, revisionId: string) =>
      send(() =>
        client.POST(at('/api/v1/nodes/{node_id}/versions/{revision_id}/restorations'), {
          params: { path: { node_id: nodeId, revision_id: revisionId } },
          body: undefined,
        }),
      ),
    postNode: (parentId: string, name: string) =>
      send(() => client.POST(at('/api/v1/nodes'), { body: { parent_id: parentId, name } })),
    deleteNode: (id: string, baseRevision?: string | null) =>
      send(() =>
        client.DELETE(at('/api/v1/nodes/{id}'), {
          params: { path: { id }, query: { base_revision: baseRevision ?? undefined } },
        }),
      ),
    /** Rename (`name`), move (`parent_id`) or both in one call; the answer is the node as the server now has it. */
    patchNode: (id: string, body: Schemas['UpdateNodeRequest']) =>
      send(() => client.PATCH(at('/api/v1/nodes/{id}'), { params: { path: { id } }, body })),
    postUploads: (body: Schemas['StartUploadRequest'], signal?: AbortSignal) =>
      send(() => client.POST(at('/api/v1/uploads'), { body, signal })),
    getUpload: (uploadId: string, signal?: AbortSignal) =>
      send(() =>
        client.GET(at('/api/v1/uploads/{upload_id}'), {
          params: { path: { upload_id: uploadId } },
          signal,
        }),
      ),
    deleteUpload: (uploadId: string) =>
      send(() =>
        client.DELETE(at('/api/v1/uploads/{upload_id}'), {
          params: { path: { upload_id: uploadId } },
        }),
      ),
    putBlock: (
      uploadId: string,
      index: number,
      block: Uint8Array,
      hashHex: string,
      signal?: AbortSignal,
    ) =>
      send(() =>
        client.PUT(at('/api/v1/uploads/{upload_id}/blocks/{index}'), {
          params: { path: { upload_id: uploadId, index }, header: { 'x-blake3': hashHex } },
          body: block as unknown as string,
          headers: octets,
          signal,
          ...bytes,
        }),
      ),
    postCommits: (body: Schemas['CommitUploadRequest'], signal?: AbortSignal) =>
      send(() => client.POST(at('/api/v1/commits'), { body, signal })),
    putStaged: (key: string, body: Uint8Array, hashHex: string, signal?: AbortSignal) =>
      send(() =>
        client.PUT(at('/api/v1/staged-uploads/{staged_key}'), {
          params: { path: { staged_key: key }, header: { 'x-blake3': hashHex } },
          body: body as unknown as string,
          headers: octets,
          signal,
          ...bytes,
        }),
      ),
    postCommitsBatch: (body: Schemas['BatchCommitRequest'], signal?: AbortSignal) =>
      send(() => client.POST(at('/api/v1/commits:batch'), { body, signal })),
  };
}

export type TreeApi = ReturnType<typeof treeCalls>;

/** Where the calls for an item go: through the share that gives access to it, or to the person's own tree. */
export const treeOf = (
  api: TreeApi & { received: (shareId: string) => TreeApi },
  shareId: string | null,
): TreeApi => (shareId === null ? api : api.received(shareId));
