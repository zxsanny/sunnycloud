import type { Client } from 'openapi-fetch';
import type { Api } from './client';
import type { Result } from './errors';
import type { paths } from './generated/schema';
import type { Send, TreeApi } from './tree';

/** The calls of an upload; everything else of a tree does not exist for a visitor. */
type UploadCalls = Pick<
  TreeApi,
  | 'postUploads'
  | 'getUpload'
  | 'deleteUpload'
  | 'putBlock'
  | 'postCommits'
  | 'putStaged'
  | 'postCommitsBatch'
>;

const map = <T, U>(result: Result<T>, to: (value: T) => U): Result<U> =>
  result.ok ? { ok: true, value: to(result.value) } : result;

const bytes = { bodySerializer: (body: unknown) => body as BodyInit };
const octets = { 'Content-Type': 'application/octet-stream' };

/**
 * The upload calls of a visitor's link (contract upload_links.md), in the shapes the upload engine knows. A request
 * leaves out the folder, the content hash and the ids, and "received" answers carry none: those members are empty here.
 */
export function linkCalls(client: Client<paths>, send: Send, token: string): UploadCalls {
  return {
    async postUploads(body, signal) {
      const { name, declared_size, client_key } = body;
      const started = await send(() =>
        client.POST('/api/v1/public-shares/{token}/uploads', {
          params: { path: { token } },
          body: { name, declared_size, client_key },
          signal,
        }),
      );
      return map(started, ({ outcome, ...session }) => ({
        ...session,
        outcome: outcome === 'received' ? ('nothing_to_send' as const) : outcome,
      }));
    },
    getUpload: (uploadId, signal) =>
      send(() =>
        client.GET('/api/v1/public-shares/{token}/uploads/{upload_id}', {
          params: { path: { token, upload_id: uploadId } },
          signal,
        }),
      ),
    deleteUpload: (uploadId) =>
      send(() =>
        client.DELETE('/api/v1/public-shares/{token}/uploads/{upload_id}', {
          params: { path: { token, upload_id: uploadId } },
        }),
      ),
    putBlock: (uploadId, index, block, hashHex, signal) =>
      send(() =>
        client.PUT('/api/v1/public-shares/{token}/uploads/{upload_id}/blocks/{index}', {
          params: { path: { token, upload_id: uploadId, index }, header: { 'x-blake3': hashHex } },
          body: block as unknown as string,
          headers: octets,
          signal,
          ...bytes,
        }),
      ),
    async postCommits(body, signal) {
      const { upload_id, name, blocklist, client_mtime } = body;
      const received = await send(() =>
        client.POST('/api/v1/public-shares/{token}/commits', {
          params: { path: { token } },
          body: { upload_id, name, blocklist, client_mtime },
          signal,
        }),
      );
      return map(received, () => ({
        outcome: 'published' as const,
        node_id: '',
        revision_id: '',
      }));
    },
    putStaged: (key, body, hashHex, signal) =>
      send(() =>
        client.PUT('/api/v1/public-shares/{token}/staged-uploads/{staged_key}', {
          params: { path: { token, staged_key: key }, header: { 'x-blake3': hashHex } },
          body: body as unknown as string,
          headers: octets,
          signal,
          ...bytes,
        }),
      ),
    async postCommitsBatch(body, signal) {
      const received = await send(() =>
        client.POST('/api/v1/public-shares/{token}/commits:batch', {
          params: { path: { token } },
          body: {
            commit_id: body.commit_id,
            entries: body.entries.map(({ staged_key, name, client_mtime }) => ({
              staged_key,
              name,
              client_mtime,
            })),
          },
          signal,
        }),
      );
      return map(received, ({ entries }) => ({
        entries: entries.map(({ status, code }) => ({
          status: status === 'received' ? ('committed' as const) : status,
          code,
        })),
      }));
    },
  };
}

/** The client with a link in the place of the person's own files. Its page shows every failure itself. */
export const linkApi = (api: Api, token: string): Api => ({
  ...api,
  ...api.link(token),
  report: (error) => {
    if (error.status === 426) api.report(error);
  },
});
