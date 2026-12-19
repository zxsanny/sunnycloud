import { BinaryPacker, type SchemeHandler } from 'packbin';
import type { DataServerList } from '$lib/api';
import { schemes } from './schemes';

export { schemes };

export type ThumbCode = 'none' | 'pending' | 'ready' | 'failed';

export interface HelloFrame {
  type: 'hello';
  version: number;
  pingIntervalS: number;
  maxClientFrame: number;
}
export interface ChangeFrame {
  type: 'change';
  epoch: bigint;
  seq: bigint;
  nodeId: string;
  nodeKind: 'file' | 'folder';
  /** 0 none, 1 pending, 2 ready, 3 failed; an unknown value is none. */
  thumb: ThumbCode;
  name: string;
  parentId: string | null;
  revisionId: string | null;
  size: bigint | null;
  /** 64 lower-case hex digits, as in the REST API. */
  contentHash: string | null;
  mediaType: string | null;
  deleted: boolean;
  /** The last item of its `seq` batch: only then may the resume point move to (epoch, seq). */
  end: boolean;
}
export interface ThumbStateFrame {
  type: 'thumbState';
  contentHash: string;
  state: ThumbCode;
}
export interface ResetFrame {
  type: 'reset';
  /** 1 epoch changed, 2 below the purge horizon, 3 cursor ahead, 4 lagged. */
  reason: number;
  epoch: bigint;
  seq: bigint;
}
export interface PongFrame {
  type: 'pong';
  nonce: number;
}
/** The server follows the folder from now on: its listing is read after this frame. */
export interface SharedOpenedFrame {
  type: 'sharedOpened';
  folderId: string;
}
/** An item of the followed folder; its members mean what they mean in `ChangeFrame`. */
export interface SharedChangeFrame extends Pick<
  ChangeFrame,
  | 'seq'
  | 'nodeId'
  | 'nodeKind'
  | 'thumb'
  | 'name'
  | 'revisionId'
  | 'size'
  | 'contentHash'
  | 'mediaType'
> {
  type: 'sharedChange';
  folderId: string;
}
export interface SharedGoneFrame {
  type: 'sharedGone';
  folderId: string;
  nodeId: string;
  seq: bigint;
}
export interface SharedEndedFrame {
  type: 'sharedEnded';
  folderId: string;
  /** 1 the share is over, 2 it is no live folder of the share, 3 it has too many items to be followed. */
  reason: number;
}
export interface SharedThumbFrame {
  type: 'sharedThumb';
  folderId: string;
  contentHash: string;
  state: ThumbCode;
}
/** A data server as the REST list gives it (`GET /api/v1/data-servers`), pushed to a socket that watches. */
export interface DataServerRowFrame {
  type: 'dataServerRow';
  server: DataServerList['items'][number];
}
/** What the page of a shared folder is told after `SharedOpened`. */
export type SharedUpdate =
  SharedChangeFrame | SharedGoneFrame | SharedEndedFrame | SharedThumbFrame;
export type ServerFrame =
  | HelloFrame
  | ChangeFrame
  | ThumbStateFrame
  | ResetFrame
  | PongFrame
  | SharedOpenedFrame
  | SharedUpdate
  | DataServerRowFrame;

export interface SubscribeFrame {
  type: 'subscribe';
  epoch: bigint;
  seq: bigint;
}
export interface PingFrame {
  type: 'ping';
  nonce: number;
}
export interface OpenSharedFrame {
  type: 'openShared';
  shareId: string;
  folderId: string;
}
export interface CloseSharedFrame {
  type: 'closeShared';
  folderId: string;
}
export interface WatchDataServersFrame {
  type: 'watchDataServers';
  watch: boolean;
}
export type ClientFrame =
  SubscribeFrame | PingFrame | OpenSharedFrame | CloseSharedFrame | WatchDataServersFrame;

/** Why a message was not decoded. A refusal is a value: bytes from the network never throw. */
export type Refusal =
  | { reason: 'empty' }
  | { reason: 'unknown_type'; type: number }
  | { reason: 'malformed'; type: number; field: string; needed: number; left: number }
  | { reason: 'invalid_value'; type: number; field: string };

export type Decoded<F> = { ok: true; frame: F } | { ok: false; refusal: Refusal };

const hex = (raw: Uint8Array) => Array.from(raw, (b) => b.toString(16).padStart(2, '0')).join('');

function uuid(raw: Uint8Array): string {
  const h = hex(raw);
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

const idBytes = (id: string) =>
  Uint8Array.from(id.replaceAll('-', '').match(/../g) ?? [], (b) => parseInt(b, 16));

const THUMBS: ThumbCode[] = ['none', 'pending', 'ready', 'failed'];
const thumbOf = (code: number): ThumbCode => THUMBS[code] ?? 'none';

const SERVER_STATES = ['waiting_for_join', 'enrolled', 'revoked'] as const;

/** Microseconds since 1970 as the REST API writes a time: `2026-11-06T10:11:12.123456Z`. */
export function rfc3339(micros: bigint): string {
  const millis = micros / 1000n - (micros % 1000n < 0n ? 1n : 0n);
  const sub = ((micros % 1_000_000n) + 1_000_000n) % 1_000_000n;
  const iso = new Date(Number(millis)).toISOString();
  return `${iso.slice(0, 19)}.${sub.toString().padStart(6, '0')}Z`;
}

function present<T>(value: T | null | undefined): value is T {
  return value !== null && value !== undefined;
}

type Handler = SchemeHandler<object>;

function dispatch(message: ArrayBuffer | Uint8Array, handlers: [Handler, ...Handler[]]) {
  const raw = message instanceof Uint8Array ? message : new Uint8Array(message);
  if (raw.length === 0) return { ok: false, refusal: { reason: 'empty' } } as const;
  const result = BinaryPacker.unpack(raw, ...handlers);
  if (result.ok) return { ok: true } as const;
  if ('actual' in result) {
    return { ok: false, refusal: { reason: 'unknown_type', type: result.actual } } as const;
  }
  // Only the short and type-mismatch refusals exist here: no scheme declares parity bytes.
  const short = 'field' in result ? result : { field: '', needed: 0, left: 0 };
  return {
    ok: false,
    refusal: {
      reason: 'malformed',
      type: raw[0] ?? 0,
      field: short.field,
      needed: short.needed,
      left: short.left,
    },
  } as const;
}

/** Decodes one message from the server. An unknown first byte is a refusal the caller ignores (contract). */
export function decodeServerFrame(message: ArrayBuffer | Uint8Array): Decoded<ServerFrame> {
  let frame: ServerFrame | null = null;
  let invalid: Refusal | null = null;
  const take = (next: ServerFrame) => {
    frame = next;
  };
  const refuse = (type: number, field: string) => {
    invalid = { reason: 'invalid_value', type, field };
  };
  const handlers = [
    schemes.hello.on((row) =>
      take({
        type: 'hello',
        version: row.version,
        pingIntervalS: row.ping_interval_s,
        maxClientFrame: row.max_client_frame,
      }),
    ),
    schemes.change.on((row) => {
      if (row.kind !== 0 && row.kind !== 1) return refuse(0x21, 'kind');
      take({
        type: 'change',
        epoch: row.epoch,
        seq: row.seq,
        nodeId: uuid(row.node_id),
        nodeKind: row.kind === 0 ? 'file' : 'folder',
        thumb: thumbOf(row.thumb),
        name: row.name,
        parentId: present(row.parent_id) ? uuid(row.parent_id) : null,
        revisionId: present(row.revision_id) ? uuid(row.revision_id) : null,
        size: present(row.size) ? row.size : null,
        contentHash: present(row.content_hash) ? hex(row.content_hash) : null,
        mediaType: present(row.media_type) ? row.media_type : null,
        deleted: row.deleted === true,
        end: row.end === true,
      });
    }),
    schemes.thumbState.on((row) =>
      take({ type: 'thumbState', contentHash: hex(row.content_hash), state: thumbOf(row.state) }),
    ),
    schemes.reset.on((row) =>
      take({ type: 'reset', reason: row.reason, epoch: row.epoch, seq: row.seq }),
    ),
    schemes.pong.on((row) => take({ type: 'pong', nonce: row.nonce })),
    schemes.sharedOpened.on((row) => take({ type: 'sharedOpened', folderId: uuid(row.folder_id) })),
    schemes.sharedChange.on((row) => {
      if (row.kind !== 0 && row.kind !== 1) return refuse(0x31, 'kind');
      take({
        type: 'sharedChange',
        folderId: uuid(row.folder_id),
        seq: row.seq,
        nodeId: uuid(row.node_id),
        nodeKind: row.kind === 0 ? 'file' : 'folder',
        thumb: thumbOf(row.thumb),
        name: row.name,
        revisionId: present(row.revision_id) ? uuid(row.revision_id) : null,
        size: present(row.size) ? row.size : null,
        contentHash: present(row.content_hash) ? hex(row.content_hash) : null,
        mediaType: present(row.media_type) ? row.media_type : null,
      });
    }),
    schemes.sharedGone.on((row) =>
      take({
        type: 'sharedGone',
        folderId: uuid(row.folder_id),
        nodeId: uuid(row.node_id),
        seq: row.seq,
      }),
    ),
    schemes.sharedEnded.on((row) =>
      take({ type: 'sharedEnded', folderId: uuid(row.folder_id), reason: row.reason }),
    ),
    schemes.sharedThumb.on((row) =>
      take({
        type: 'sharedThumb',
        folderId: uuid(row.folder_id),
        contentHash: hex(row.content_hash),
        state: thumbOf(row.state),
      }),
    ),
    schemes.dataServerRow.on((row) => {
      const state = SERVER_STATES[row.state - 1];
      if (state === undefined) return refuse(0x70, 'state');
      const time = (micros: bigint | null | undefined) =>
        present(micros) ? rfc3339(micros) : null;
      take({
        type: 'dataServerRow',
        server: {
          id: uuid(row.id),
          name: row.name,
          state,
          added_at: rfc3339(row.added_at),
          enrolled_at: time(row.enrolled_at),
          revoked_at: time(row.revoked_at),
          last_contact_at: time(row.last_contact_at),
          bundle_version: present(row.bundle_version) ? Number(row.bundle_version) : null,
          confirmed_key_ids: [...row.confirmed_key_ids],
          needs_new_enrolment: row.needs_new_enrolment === true,
        },
      });
    }),
  ] as unknown as [Handler, ...Handler[]];
  const outcome = dispatch(message, handlers);
  if (!outcome.ok) return outcome;
  if (invalid !== null) return { ok: false, refusal: invalid };
  if (frame === null) {
    return { ok: false, refusal: { reason: 'malformed', type: 0, field: '', needed: 0, left: 0 } };
  }
  return { ok: true, frame };
}

/** The server-side view of a client message; the client itself only encodes these, tests decode them. */
export function decodeClientFrame(message: ArrayBuffer | Uint8Array): Decoded<ClientFrame> {
  let frame: ClientFrame | null = null;
  const handlers = [
    schemes.subscribe.on((row) => {
      frame = { type: 'subscribe', epoch: row.epoch, seq: row.seq };
    }),
    schemes.ping.on((row) => {
      frame = { type: 'ping', nonce: row.nonce };
    }),
    schemes.openShared.on((row) => {
      frame = {
        type: 'openShared',
        shareId: uuid(row.share_id),
        folderId: uuid(row.folder_id),
      };
    }),
    schemes.closeShared.on((row) => {
      frame = { type: 'closeShared', folderId: uuid(row.folder_id) };
    }),
    schemes.watchDataServers.on((row) => {
      frame = { type: 'watchDataServers', watch: row.watch === 1 };
    }),
  ] as unknown as [Handler, ...Handler[]];
  const outcome = dispatch(message, handlers);
  if (!outcome.ok) return outcome;
  if (frame === null) {
    return { ok: false, refusal: { reason: 'malformed', type: 0, field: '', needed: 0, left: 0 } };
  }
  return { ok: true, frame };
}

export function encodeSubscribe(epoch: bigint, seq: bigint): Uint8Array {
  return BinaryPacker.pack(schemes.subscribe, { epoch, seq });
}

export function encodePing(nonce: number): Uint8Array {
  return BinaryPacker.pack(schemes.ping, { nonce });
}

export function encodeOpenShared(shareId: string, folderId: string): Uint8Array {
  return BinaryPacker.pack(schemes.openShared, {
    share_id: idBytes(shareId),
    folder_id: idBytes(folderId),
  });
}

export function encodeCloseShared(folderId: string): Uint8Array {
  return BinaryPacker.pack(schemes.closeShared, { folder_id: idBytes(folderId) });
}

/** 1 starts the watch (and asks the server to look at once when it runs), 0 stops it. */
export function encodeWatchDataServers(watch: boolean): Uint8Array {
  return BinaryPacker.pack(schemes.watchDataServers, { watch: watch ? 1 : 0 });
}
