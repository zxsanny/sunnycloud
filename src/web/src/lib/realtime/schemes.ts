import { bool, bytes, flags, group, list, scheme, u16, u32, u64, u8, utf8 } from 'packbin';

/**
 * The byte layouts of the frames of the realtime channel (contract realtime.md). A frame is one binary message, byte
 * 0 is the scheme number, integers are little-endian, `u64` is `bigint`. packbin reads member names from the source
 * text of the accessor lambdas, so every accessor below is the plain form `(x: Row) => x.member`, and a test runs the
 * decoder against a minified build to keep it that way.
 */

// Row shapes: the member names are the field names of the contract.
class SubscribeRow {
  epoch = 0n;
  seq = 0n;
}
class PingRow {
  nonce = 0;
}
class HelloRow {
  version = 0;
  ping_interval_s = 0;
  max_client_frame = 0;
}
class ChangeRow {
  epoch = 0n;
  seq = 0n;
  node_id: Uint8Array = new Uint8Array(16);
  kind = 0;
  thumb = 0;
  name = '';
  parent_id: Uint8Array | null = null;
  revision_id: Uint8Array | null = null;
  size: bigint | null = null;
  content_hash: Uint8Array | null = null;
  media_type: string | null = null;
  deleted: boolean | null = null;
  end: boolean | null = null;
}
class ThumbStateRow {
  content_hash: Uint8Array = new Uint8Array(32);
  state = 0;
}
class OpenSharedRow {
  share_id: Uint8Array = new Uint8Array(16);
  folder_id: Uint8Array = new Uint8Array(16);
}
class SharedFolderRow {
  folder_id: Uint8Array = new Uint8Array(16);
}
class SharedChangeRow {
  folder_id: Uint8Array = new Uint8Array(16);
  seq = 0n;
  node_id: Uint8Array = new Uint8Array(16);
  kind = 0;
  thumb = 0;
  name = '';
  revision_id: Uint8Array | null = null;
  size: bigint | null = null;
  content_hash: Uint8Array | null = null;
  media_type: string | null = null;
}
class SharedGoneRow {
  folder_id: Uint8Array = new Uint8Array(16);
  node_id: Uint8Array = new Uint8Array(16);
  seq = 0n;
}
class SharedEndedRow {
  folder_id: Uint8Array = new Uint8Array(16);
  reason = 0;
}
class SharedThumbRow {
  folder_id: Uint8Array = new Uint8Array(16);
  content_hash: Uint8Array = new Uint8Array(32);
  state = 0;
}
class WatchDataServersRow {
  watch = 0;
}
/** Times are microseconds since 1970 (UTC). */
class DataServerRow {
  id: Uint8Array = new Uint8Array(16);
  state = 0;
  added_at = 0n;
  name = '';
  confirmed_key_ids: number[] = [];
  enrolled_at: bigint | null = null;
  revoked_at: bigint | null = null;
  last_contact_at: bigint | null = null;
  bundle_version: bigint | null = null;
  needs_new_enrolment: boolean | null = null;
}
class ResetRow {
  reason = 0;
  epoch = 0n;
  seq = 0n;
}

export const schemes = {
  subscribe: scheme<SubscribeRow>(
    0x01,
    u64(0, (x: SubscribeRow) => x.epoch),
    u64(1, (x: SubscribeRow) => x.seq),
  ),
  ping: scheme<PingRow>(
    0x02,
    u32(0, (x: PingRow) => x.nonce),
  ),
  hello: scheme<HelloRow>(
    0x20,
    u16(0, (x: HelloRow) => x.version),
    u16(1, (x: HelloRow) => x.ping_interval_s),
    u32(2, (x: HelloRow) => x.max_client_frame),
  ),
  change: scheme<ChangeRow>(
    0x21,
    u64(0, (x: ChangeRow) => x.epoch),
    u64(1, (x: ChangeRow) => x.seq),
    bytes(2, (x: ChangeRow) => x.node_id, 16),
    u8(3, (x: ChangeRow) => x.kind),
    u8(4, (x: ChangeRow) => x.thumb),
    utf8(5, (x: ChangeRow) => x.name),
    flags(6, [
      bytes(6, (x: ChangeRow) => x.parent_id, 16),
      bytes(7, (x: ChangeRow) => x.revision_id, 16),
      u64(8, (x: ChangeRow) => x.size),
      bytes(9, (x: ChangeRow) => x.content_hash, 32),
      utf8(10, (x: ChangeRow) => x.media_type),
      bool(11, (x: ChangeRow) => x.deleted),
      bool(12, (x: ChangeRow) => x.end),
    ]),
  ),
  thumbState: scheme<ThumbStateRow>(
    0x22,
    bytes(0, (x: ThumbStateRow) => x.content_hash, 32),
    u8(1, (x: ThumbStateRow) => x.state),
  ),
  reset: scheme<ResetRow>(
    0x23,
    u8(0, (x: ResetRow) => x.reason),
    u64(1, (x: ResetRow) => x.epoch),
    u64(2, (x: ResetRow) => x.seq),
  ),
  pong: scheme<PingRow>(
    0x24,
    u32(0, (x: PingRow) => x.nonce),
  ),
  openShared: scheme<OpenSharedRow>(
    0x10,
    bytes(0, (x: OpenSharedRow) => x.share_id, 16),
    bytes(1, (x: OpenSharedRow) => x.folder_id, 16),
  ),
  closeShared: scheme<SharedFolderRow>(
    0x11,
    bytes(0, (x: SharedFolderRow) => x.folder_id, 16),
  ),
  sharedOpened: scheme<SharedFolderRow>(
    0x30,
    bytes(0, (x: SharedFolderRow) => x.folder_id, 16),
  ),
  sharedChange: scheme<SharedChangeRow>(
    0x31,
    bytes(0, (x: SharedChangeRow) => x.folder_id, 16),
    u64(1, (x: SharedChangeRow) => x.seq),
    bytes(2, (x: SharedChangeRow) => x.node_id, 16),
    u8(3, (x: SharedChangeRow) => x.kind),
    u8(4, (x: SharedChangeRow) => x.thumb),
    utf8(5, (x: SharedChangeRow) => x.name),
    flags(6, [
      bytes(6, (x: SharedChangeRow) => x.revision_id, 16),
      u64(7, (x: SharedChangeRow) => x.size),
      bytes(8, (x: SharedChangeRow) => x.content_hash, 32),
      utf8(9, (x: SharedChangeRow) => x.media_type),
    ]),
  ),
  sharedGone: scheme<SharedGoneRow>(
    0x32,
    bytes(0, (x: SharedGoneRow) => x.folder_id, 16),
    bytes(1, (x: SharedGoneRow) => x.node_id, 16),
    u64(2, (x: SharedGoneRow) => x.seq),
  ),
  sharedEnded: scheme<SharedEndedRow>(
    0x33,
    bytes(0, (x: SharedEndedRow) => x.folder_id, 16),
    u8(1, (x: SharedEndedRow) => x.reason),
  ),
  sharedThumb: scheme<SharedThumbRow>(
    0x34,
    bytes(0, (x: SharedThumbRow) => x.folder_id, 16),
    bytes(1, (x: SharedThumbRow) => x.content_hash, 32),
    u8(2, (x: SharedThumbRow) => x.state),
  ),
  watchDataServers: scheme<WatchDataServersRow>(
    0x60,
    u8(0, (x: WatchDataServersRow) => x.watch),
  ),
  // A list takes no field id: the `flags` after it is anchored at 4, as in the server's scheme.
  dataServerRow: scheme<DataServerRow>(
    0x70,
    bytes(0, (x: DataServerRow) => x.id, 16),
    u8(1, (x: DataServerRow) => x.state),
    u64(2, (x: DataServerRow) => x.added_at),
    utf8(3, (x: DataServerRow) => x.name),
    list(
      (x: DataServerRow) => x.confirmed_key_ids,
      u16(0, (x: number) => x),
    ),
    flags(4, [
      u64(4, (x: DataServerRow) => x.enrolled_at),
      u64(5, (x: DataServerRow) => x.revoked_at),
      u64(6, (x: DataServerRow) => x.last_contact_at),
      u64(7, (x: DataServerRow) => x.bundle_version),
      group(8, (x: DataServerRow) => x.needs_new_enrolment),
    ]),
  ),
};
