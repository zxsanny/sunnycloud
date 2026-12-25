import createClient, { type Middleware } from 'openapi-fetch';
import { type ApiError, type Result, networkError, parseHttpError } from './errors';
import type { components, paths } from './generated/schema';
import { type ServerLimits, serverLimitsOf } from './limits';
import { uuidV7 } from './requestId';
import { withRenewal } from './renewal';
import { linkCalls } from './link';
import { pathsOf, treeCalls, type Raw } from './tree';

export type Account = components['schemas']['Account'];
export type ProviderList = components['schemas']['ProviderList'];
export type LoginAttemptRequest = components['schemas']['LoginAttemptRequest'];
export type Quota = components['schemas']['Quota'];
export type NodeView = components['schemas']['NodeView'];
export type NodeListing = components['schemas']['NodeListing'];
export type UpdateNodeRequest = components['schemas']['UpdateNodeRequest'];
export type StartUploadRequest = components['schemas']['StartUploadRequest'];
export type StartUploadOutcome = components['schemas']['StartUploadOutcome'];
export type UploadState = components['schemas']['UploadState'];
export type Staged = components['schemas']['Staged'];
export type CommitUploadRequest = components['schemas']['CommitUploadRequest'];
export type Committed = components['schemas']['Committed'];
export type BatchCommitRequest = components['schemas']['BatchCommitRequest'];
export type BatchCommitResult = components['schemas']['BatchCommitResult'];
export type ThumbnailStates = components['schemas']['ThumbnailStates'];
export type RevisionView = components['schemas']['RevisionView'];
/** What a link answers: a file to download, or (an upload link) a folder that takes files. */
export type LinkOpen = components['schemas']['ShareOpen'];
export type ShareOpen = Extract<LinkOpen, { size: number }>;
/** What a visitor learns of a link that takes files. */
export type UploadLinkOpen = Extract<LinkOpen, { bytes_left: number }>;
export type DeviceList = components['schemas']['DeviceList'];
export type SessionList = components['schemas']['SessionList'];
export type IdentityLinkAttemptRequest = components['schemas']['IdentityLinkAttemptRequest'];
export type AccountDeletionAccepted = components['schemas']['AccountDeletionAccepted'];
export type DeviceGrantApproval = components['schemas']['DeviceGrantApproval'];
export type DeviceGrantDecision = components['schemas']['DeviceGrantDecision']['decision'];
export type AdminUserList = components['schemas']['AdminUserList'];
export type AdminUserUpdate = components['schemas']['AdminUserUpdate'];
export type AdminActivity = components['schemas']['AdminActivity'];
export interface AdminActivityQuery {
  person?: string;
  kind?: string;
  from?: string;
  to?: string;
  before?: number;
}
export type AdminHealth = components['schemas']['AdminHealth'];
export type InviteList = components['schemas']['InviteList'];
export type AdminTeam = components['schemas']['AdminTeam'];
export type AdminTeamList = components['schemas']['AdminTeamList'];
export type CreatedInvite = components['schemas']['CreatedInvite'];
export type DataServerList = components['schemas']['DataServerList'];
export type StorageMachine = components['schemas']['StorageMachineList']['items'][number];
export type AddedDataServer = components['schemas']['AddedDataServer'];
export type DataServerKeyGate = components['schemas']['DataServerKeyGate'];
export type GoogleDriveImportRun = components['schemas']['GoogleDriveImportRun'];
export type GoogleDriveConnection = components['schemas']['GoogleDriveConnection'];
export type GoogleDriveImportStart = components['schemas']['GoogleDriveImportStart'];
export type GoogleDriveImportAction = components['schemas']['GoogleDriveImportAction']['action'];
export type GoogleDriveFolder = components['schemas']['GoogleDriveFolderList']['folders'][number];
export type ShareList = components['schemas']['ShareList'];
export type ShareCreateRequest = components['schemas']['ShareCreateRequest'];
export type CreatedShare = components['schemas']['CreatedShare'];
export type PersonList = components['schemas']['PersonList'];
export type ShareMemberList = components['schemas']['ShareMemberList'];
export type ReceivedShare = components['schemas']['ReceivedShareList']['items'][number];
export type TrashPage = components['schemas']['TrashPage'];
export type TrashItem = TrashPage['items'][number];
export type VersionPage = components['schemas']['VersionPage'];
export type FileVersion = VersionPage['current'];
export type TrashRestored = components['schemas']['TrashRestored'];
type ShareRole = components['schemas']['ShareMemberRequest']['role'];

/**
 * A content route that answers Range: the node's current revision, one named revision, or a share link (`id` is its
 * token). `shareId`: the node or revision belongs to a share the caller received.
 */
export type ContentRoute =
  | { kind: 'node' | 'revision'; id: string; shareId?: string | null }
  | { kind: 'share'; id: string };

/** The answer of one ranged content request: the status (206 for a range) and the body as a stream. */
export interface ContentAnswer {
  status: number;
  body: ReadableStream<Uint8Array> | null;
}

/** A vault header changes only against the tag of the one before (`If-Match`). */
const etagOf = (response: Response) => response.headers.get('ETag') ?? '';

export interface ApiOptions {
  /** Receives the finished Request (openapi-fetch's contract); the default is the global fetch. */
  fetch?: (request: Request) => Promise<Response>;
  /** Same origin as the page. A Request needs an absolute URL outside a browser page (tests). */
  origin?: string;
  version?: string;
}

/**
 * The one way the app talks to the server. Every call returns a Result; nothing throws except
 * programming errors. After a 426 the client sends nothing more until the page is reloaded.
 */
export function createApi(options: ApiOptions = {}) {
  const version = options.version ?? __APP_VERSION__;
  const origin = options.origin ?? globalThis.location.origin;
  const transport = options.fetch ?? ((request: Request) => globalThis.fetch(request));
  const client = createClient<paths>({
    baseUrl: origin,
    credentials: 'same-origin',
    fetch: options.fetch ?? withRenewal(transport, origin, version),
  });
  const headers: Middleware = {
    onRequest({ request }) {
      request.headers.set('X-Request-Id', uuidV7());
      request.headers.set('X-Sunnycloud-Client', `web/${version}`);
      return request;
    },
  };
  client.use(headers);

  let errorHandler: (error: ApiError) => void = () => {};
  let upgradeRequired: ApiError | null = null;

  function fail<T>(error: ApiError): Result<T> {
    if (error.status === 426) upgradeRequired = error;
    errorHandler(error);
    return { ok: false, error };
  }

  async function send<T>(run: () => Promise<Raw<T>>): Promise<Result<T>> {
    if (upgradeRequired !== null) return { ok: false, error: upgradeRequired };
    let raw: Raw<T>;
    try {
      raw = await run();
    } catch (cause) {
      // fetch rejects with TypeError when no answer arrived; an abort is a DOMException.
      if (cause instanceof TypeError || cause instanceof DOMException) {
        return fail(networkError());
      }
      throw cause;
    }
    if (raw.response.ok && raw.error === undefined) {
      return { ok: true, value: raw.data as T };
    }
    return fail(parseHttpError(raw.response, raw.error));
  }

  return {
    ...treeCalls(client, send, null),
    /** The same calls for the item of a share the caller received. */
    received: (shareId: string) => treeCalls(client, send, shareId),
    /** The upload calls of a visitor's link; `linkApi` puts them in the place of the person's own. */
    link: (token: string) => linkCalls(client, send, token),
    /** True once the server answered 426: nothing more is sent until the page reloads. */
    upgradeRequired: () => upgradeRequired !== null,
    /** Runs the error handler for a failure that did not come through this client (a Worker's). */
    report(error: ApiError) {
      fail(error);
    },
    /** Called for every failed call, before the result is returned. One handler: the app-level notices. */
    setErrorHandler(handler: (error: ApiError) => void) {
      errorHandler = handler;
    },
    /** The third-party notices the build ships beside the page (a static file, not an API route; owner decision D36). */
    getThirdPartyLicences: () =>
      send<string>(async () => {
        const response = await transport(new Request(new URL('/third-party-licences.txt', origin)));
        return response.ok ? { data: await response.text(), response } : { response };
      }),
    getAuthProviders: () => send(() => client.GET('/api/v1/auth/providers')),
    postLoginAttempt: (body: LoginAttemptRequest) =>
      send(() => client.POST('/api/v1/auth/login-attempts', { body })),
    getAccountsMe: () => send(() => client.GET('/api/v1/accounts/me')),
    getAccountsMeQuota: () => send(() => client.GET('/api/v1/accounts/me/quota')),
    getSessions: () => send(() => client.GET('/api/v1/sessions')),
    deleteSessionsCurrent: () => send(() => client.DELETE('/api/v1/sessions/current')),
    /** Signs out one session of the caller; never the current one (that is `deleteSessionsCurrent`). */
    deleteSession: (id: string) =>
      send(() => client.DELETE('/api/v1/sessions/{id}', { params: { path: { id } } })),
    deleteAccountsMe: (confirmation: string) =>
      send(() => client.DELETE('/api/v1/accounts/me', { body: { confirmation } })),
    getDevices: () => send(() => client.GET('/api/v1/devices')),
    deleteDevice: (id: string) =>
      send(() => client.DELETE('/api/v1/devices/{id}', { params: { path: { id } } })),
    postIdentityLinkAttempt: (body: IdentityLinkAttemptRequest) =>
      send(() => client.POST('/api/v1/identity-link-attempts', { body })),
    /** Whether the person's Google Drive is connected; 404 `feature_off` when the server has no Google client. */
    getGoogleDriveConnection: () =>
      send(() => client.GET('/api/v1/imports/google-drive/connection')),
    /** Google's authorization URL; Google sends the browser back to `/imports/google-drive`. */
    postGoogleDriveConnection: () =>
      send(() => client.POST('/api/v1/imports/google-drive/connection', { body: {} })),
    /** Revokes the access at Google and deletes the token; copied files stay. */
    deleteGoogleDriveConnection: () =>
      send(() => client.DELETE('/api/v1/imports/google-drive/connection')),
    /** The active run, else the latest one; 404 `not_found` when the person never started one. */
    getGoogleDriveRunsCurrent: () =>
      send(() => client.GET('/api/v1/imports/google-drive/runs/current')),
    postGoogleDriveRun: (body: GoogleDriveImportStart) =>
      send(() => client.POST('/api/v1/imports/google-drive/runs', { body })),
    /** The folders inside one Drive folder (none: the top of My Drive), for the folder picker; read from Google. */
    getGoogleDriveFolders: (parent?: string) =>
      send(() =>
        client.GET('/api/v1/imports/google-drive/folders', { params: { query: { parent } } }),
      ),
    patchGoogleDriveRunsCurrent: (action: GoogleDriveImportAction) =>
      send(() => client.PATCH('/api/v1/imports/google-drive/runs/current', { body: { action } })),
    getDeviceGrant: (userCode: string) =>
      send(() =>
        client.GET('/api/v1/device-grants', { params: { query: { user_code: userCode } } }),
      ),
    patchDeviceGrant: (id: string, decision: DeviceGrantDecision) =>
      send(() =>
        client.PATCH('/api/v1/device-grants/{id}', {
          params: { path: { id } },
          body: { decision },
        }),
      ),
    getAdminUsers: (offset?: number, limit?: number) =>
      send(() => client.GET('/api/v1/admin/users', { params: { query: { offset, limit } } })),
    patchAdminUser: (id: string, body: AdminUserUpdate) =>
      send(() => client.PATCH('/api/v1/admin/users/{id}', { params: { path: { id } }, body })),
    /** Final: erases the person's files too (202 with the deadline). */
    deleteAdminUser: (id: string) =>
      send(() => client.DELETE('/api/v1/admin/users/{id}', { params: { path: { id } } })),
    getAdminActivity: (query: AdminActivityQuery) =>
      send(() => client.GET('/api/v1/admin/activity', { params: { query } })),
    /** `limit` in whole bytes; null restores the installation default. */
    putAdminUserQuota: (id: string, limit: number | null) =>
      send(() =>
        client.PUT('/api/v1/admin/users/{id}/quota', {
          params: { path: { id } },
          body: { limit },
        }),
      ),
    getAdminSpaceLimits: () => send(() => client.GET('/api/v1/admin/space-limits')),
    /** `server` is `main` or a data server's id; `limit` in whole bytes, null removes it. */
    putAdminSpaceLimit: (server: string, limit: number | null) =>
      send(() =>
        client.PUT('/api/v1/admin/space-limits/{server}', {
          params: { path: { server } },
          body: { limit },
        }),
      ),
    getAdminTeams: () => send(() => client.GET('/api/v1/admin/teams')),
    postAdminTeam: (name: string) =>
      send(() => client.POST('/api/v1/admin/teams', { body: { name } })),
    patchAdminTeam: (id: string, name: string) =>
      send(() =>
        client.PATCH('/api/v1/admin/teams/{id}', { params: { path: { id } }, body: { name } }),
      ),
    /** Deletes the team's folder and every file in it, as an account is deleted. */
    deleteAdminTeam: (id: string) =>
      send(() => client.DELETE('/api/v1/admin/teams/{id}', { params: { path: { id } } })),
    putAdminTeamMember: (id: string, memberId: string, role: 'viewer' | 'editor') =>
      send(() =>
        client.PUT('/api/v1/admin/teams/{id}/members/{member_id}', {
          params: { path: { id, member_id: memberId } },
          body: { role },
        }),
      ),
    deleteAdminTeamMember: (id: string, memberId: string) =>
      send(() =>
        client.DELETE('/api/v1/admin/teams/{id}/members/{member_id}', {
          params: { path: { id, member_id: memberId } },
        }),
      ),
    getAdminInvites: () => send(() => client.GET('/api/v1/admin/invites')),
    /** The answer carries the plaintext token, the only time any answer does. */
    postAdminInvite: (note: string) =>
      send(() => client.POST('/api/v1/admin/invites', { body: { note } })),
    deleteAdminInvite: (id: string) =>
      send(() => client.DELETE('/api/v1/admin/invites/{id}', { params: { path: { id } } })),
    getAdminHealth: () => send(() => client.GET('/api/v1/admin/health')),
    getStorageMachines: () => send(() => client.GET('/api/v1/storage-machines')),
    /** The answer carries the join code, the only time any answer does. */
    postStorageMachine: (name: string) =>
      send(() => client.POST('/api/v1/storage-machines', { body: { name } })),
    deleteStorageMachine: (id: string) =>
      send(() => client.DELETE('/api/v1/storage-machines/{id}', { params: { path: { id } } })),
    getAdminStorageMachines: () => send(() => client.GET('/api/v1/admin/storage-machines')),
    deleteAdminStorageMachine: (id: string) =>
      send(() =>
        client.DELETE('/api/v1/admin/storage-machines/{id}', { params: { path: { id } } }),
      ),
    putAdminStorageLending: (id: string, mayLend: boolean) =>
      send(() =>
        client.PUT('/api/v1/admin/users/{id}/storage-lending', {
          params: { path: { id } },
          body: { may_lend: mayLend },
        }),
      ),
    postAdminStorageEraseRelease: () =>
      send(() => client.POST('/api/v1/admin/storage-erase-releases', { body: {} })),
    getAdminDataServers: () => send(() => client.GET('/api/v1/admin/data-servers')),
    /** The answer carries the join code, the only time any answer does. */
    postAdminDataServer: (name: string) =>
      send(() => client.POST('/api/v1/admin/data-servers', { body: { name } })),
    postAdminDataServerTokenRotation: (id: string) =>
      send(() =>
        client.POST('/api/v1/admin/data-servers/{id}/token-rotations', {
          params: { path: { id } },
          body: {},
        }),
      ),
    deleteAdminDataServer: (id: string) =>
      send(() => client.DELETE('/api/v1/admin/data-servers/{id}', { params: { path: { id } } })),
    /** The gate of the newest master key of the main server's ring: the key that becomes current next. */
    getAdminNewestDataServerGate: () =>
      send(() => client.GET('/api/v1/admin/master-keys/newest/data-server-gate')),
    getAdminDataServerGate: (key: number) =>
      send(() =>
        client.GET('/api/v1/admin/master-keys/{key}/data-server-gate', {
          params: { path: { key } },
        }),
      ),
    putAdminDataServerGateOverride: (key: number) =>
      send(() =>
        client.PUT('/api/v1/admin/master-keys/{key}/data-server-gate-override', {
          params: { path: { key } },
          body: {},
        }),
      ),
    getServerLimits: async (): Promise<Result<ServerLimits>> => {
      const result = await send(() => client.GET('/api/v1/server-info'));
      return result.ok ? { ok: true, value: serverLimitsOf(result.value) } : result;
    },
    getChangesHead: () => send(() => client.GET('/api/v1/changes/head')),
    getNodesRoot: () => send(() => client.GET('/api/v1/nodes/root')),
    getPublicShare: (token: string) =>
      send(() => client.GET('/api/v1/public-shares/{token}', { params: { path: { token } } })),
    /** 204 sets the grant cookie (HttpOnly, path-scoped to this link); the password travels only in this body. */
    postSharePasswordVerification: (token: string, password: string) =>
      send(() =>
        client.POST('/api/v1/public-shares/{token}/password-verifications', {
          params: { path: { token } },
          body: { password },
        }),
      ),
    /** The links of one file; never carries a token. */
    getShares: (nodeId: string) =>
      send(() => client.GET('/api/v1/shares', { params: { query: { node_id: nodeId } } })),
    /** The answer carries the plaintext token, the only time any answer does. Omit `expires_in` for the server's default. */
    postShare: (body: ShareCreateRequest) => send(() => client.POST('/api/v1/shares', { body })),
    deleteShare: (id: string) =>
      send(() => client.DELETE('/api/v1/shares/{id}', { params: { path: { id } } })),
    /** At most 20 people of this server whose name holds `name`, the caller left out. */
    getPeople: (name: string) =>
      send(() => client.GET('/api/v1/people', { params: { query: { name } } })),
    /** Who has access to a file or folder of the caller. */
    getMembers: (nodeId: string) =>
      send(() => client.GET('/api/v1/nodes/{id}/members', { params: { path: { id: nodeId } } })),
    putMember: (nodeId: string, memberId: string, role: ShareRole) =>
      send(() =>
        client.PUT('/api/v1/nodes/{id}/members/{member_id}', {
          params: { path: { id: nodeId, member_id: memberId } },
          body: { role },
        }),
      ),
    deleteMember: (nodeId: string, memberId: string) =>
      send(() =>
        client.DELETE('/api/v1/nodes/{id}/members/{member_id}', {
          params: { path: { id: nodeId, member_id: memberId } },
        }),
      ),
    /** What others share with the caller, the newest first. */
    getReceivedShares: () => send(() => client.GET('/api/v1/received-shares')),
    /** The caller leaves the share; it changes nothing for anybody else. */
    deleteReceivedShare: (shareId: string) =>
      send(() =>
        client.DELETE('/api/v1/received-shares/{share_id}', {
          params: { path: { share_id: shareId } },
        }),
      ),
    /** What the caller deleted and can still restore, newest first (ADR-008). */
    getTrashItems: (after?: string | null, limit?: number) =>
      send(() =>
        client.GET('/api/v1/trash-items', {
          params: { query: { after: after ?? undefined, limit } },
        }),
      ),
    /** Brings the item back with everything deleted with it. */
    postTrashRestoration: (id: string) =>
      send(() =>
        client.POST('/api/v1/trash-items/{id}/restorations', {
          params: { path: { id } },
          body: undefined,
        }),
      ),
    /** Deletes the item and everything deleted with it for good. */
    deleteTrashItem: (id: string) =>
      send(() => client.DELETE('/api/v1/trash-items/{id}', { params: { path: { id } } })),
    /** Deletes every trash item for good. */
    deleteTrashItems: () => send(() => client.DELETE('/api/v1/trash-items')),
    /** Bytes `start..=end` of a file's content, as a stream: the body is never read into one buffer. */
    getContentRange: (route: ContentRoute, start: number, end: number, signal?: AbortSignal) =>
      send<ContentAnswer>(async () => {
        const init = {
          headers: { Range: `bytes=${start}-${end}` },
          parseAs: 'stream' as const,
          signal,
        };
        const at = pathsOf(route.kind === 'share' ? null : (route.shareId ?? null));
        const raw =
          route.kind === 'node'
            ? await client.GET(at('/api/v1/nodes/{node_id}/content'), {
                params: { path: { node_id: route.id } },
                ...init,
              })
            : route.kind === 'share'
              ? await client.GET('/api/v1/public-shares/{token}/content', {
                  params: { path: { token: route.id } },
                  ...init,
                })
              : await client.GET(at('/api/v1/revisions/{revision_id}/content'), {
                  params: { path: { revision_id: route.id } },
                  ...init,
                });
        return {
          error: raw.error,
          response: raw.response,
          data: { status: raw.response.status, body: raw.response.body },
        };
      }),
    /** The account's vault, or no entry. */
    getVaults: () => send(() => client.GET('/api/v1/vaults')),
    postVault: (body: { root_node_id: string; header: string }) =>
      send<{ id: string; etag: string }>(async () => {
        const { data, error, response } = await client.POST('/api/v1/vaults', { body });
        return { error, response, data: data && { id: data.id, etag: etagOf(response) } };
      }),
    getVault: (id: string) =>
      send<{ header: string; etag: string }>(async () => {
        const path = { id };
        const { data, error, response } = await client.GET('/api/v1/vaults/{id}', {
          params: { path },
        });
        return { error, response, data: data && { header: data.header, etag: etagOf(response) } };
      }),
    putVaultHeader: (id: string, header: string, etag: string) =>
      send<{ etag: string }>(async () => {
        const { error, response } = await client.PUT('/api/v1/vaults/{id}/header', {
          params: { path: { id }, header: { 'If-Match': etag } },
          body: { header },
        });
        return { error, response, data: { etag: etagOf(response) } };
      }),
    /** Ids only: nothing that was typed leaves the browser. */
    postVaultUnlockFailure: (id: string) =>
      send(() =>
        client.POST('/api/v1/vaults/{id}/unlock-failures', {
          params: { path: { id } },
          body: undefined,
        }),
      ),
    /** The owner's vault header, when the share is of the owner's vault root (ADR-021). */
    getSharedVault: (shareId: string) =>
      send<{ id: string; root_node_id: string; header: string; etag: string }>(async () => {
        const { data, error, response } = await client.GET(
          '/api/v1/received-shares/{share_id}/vault',
          { params: { path: { share_id: shareId } } },
        );
        return { error, response, data: data && { ...data, etag: etagOf(response) } };
      }),
    /** Ids only, as `postVaultUnlockFailure`; the owner sees the member as the one who failed. */
    postSharedVaultUnlockFailure: (shareId: string) =>
      send(() =>
        client.POST('/api/v1/received-shares/{share_id}/vault/unlock-failures', {
          params: { path: { share_id: shareId } },
          body: undefined,
        }),
      ),
    postThumbnailStates: (contentHashes: string[]) =>
      send(() =>
        client.POST('/api/v1/thumbnail-states', { body: { content_hashes: contentHashes } }),
      ),
  };
}

export type Api = ReturnType<typeof createApi>;

export const api: Api = createApi();
