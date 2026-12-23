import { BinaryPacker } from 'packbin';
import type { ServerFrame } from '../../src/lib/realtime';
import { schemes } from '../../src/lib/realtime/schemes';

/** The row packbin packs for a decoded server frame, to prove fields and bytes agree both ways. */
export function repack(frame: ServerFrame): Uint8Array {
  const raw = (hex: string | null) =>
    hex === null
      ? null
      : Uint8Array.from(hex.replaceAll('-', '').match(/../g) ?? [], (b) => parseInt(b, 16));
  switch (frame.type) {
    case 'hello':
      return BinaryPacker.pack(schemes.hello, {
        version: frame.version,
        ping_interval_s: frame.pingIntervalS,
        max_client_frame: frame.maxClientFrame,
      });
    case 'pong':
      return BinaryPacker.pack(schemes.pong, { nonce: frame.nonce });
    case 'reset':
      return BinaryPacker.pack(schemes.reset, {
        reason: frame.reason,
        epoch: frame.epoch,
        seq: frame.seq,
      });
    case 'thumbState':
      return BinaryPacker.pack(schemes.thumbState, {
        content_hash: raw(frame.contentHash) as Uint8Array,
        state: ['none', 'pending', 'ready', 'failed'].indexOf(frame.state),
      });
    case 'change':
      return BinaryPacker.pack(schemes.change, {
        epoch: frame.epoch,
        seq: frame.seq,
        node_id: raw(frame.nodeId) as Uint8Array,
        kind: frame.nodeKind === 'file' ? 0 : 1,
        thumb: ['none', 'pending', 'ready', 'failed'].indexOf(frame.thumb),
        name: frame.name,
        parent_id: raw(frame.parentId),
        revision_id: raw(frame.revisionId),
        size: frame.size,
        content_hash: raw(frame.contentHash),
        media_type: frame.mediaType,
        deleted: frame.deleted ? true : null,
        end: frame.end ? true : null,
      });
    case 'sharedOpened':
      return BinaryPacker.pack(schemes.sharedOpened, {
        folder_id: raw(frame.folderId) as Uint8Array,
      });
    case 'sharedChange':
      return BinaryPacker.pack(schemes.sharedChange, {
        folder_id: raw(frame.folderId) as Uint8Array,
        seq: frame.seq,
        node_id: raw(frame.nodeId) as Uint8Array,
        kind: frame.nodeKind === 'file' ? 0 : 1,
        thumb: ['none', 'pending', 'ready', 'failed'].indexOf(frame.thumb),
        name: frame.name,
        revision_id: raw(frame.revisionId),
        size: frame.size,
        content_hash: raw(frame.contentHash),
        media_type: frame.mediaType,
      });
    case 'sharedGone':
      return BinaryPacker.pack(schemes.sharedGone, {
        folder_id: raw(frame.folderId) as Uint8Array,
        node_id: raw(frame.nodeId) as Uint8Array,
        seq: frame.seq,
      });
    case 'sharedEnded':
      return BinaryPacker.pack(schemes.sharedEnded, {
        folder_id: raw(frame.folderId) as Uint8Array,
        reason: frame.reason,
      });
    case 'sharedThumb':
      return BinaryPacker.pack(schemes.sharedThumb, {
        folder_id: raw(frame.folderId) as Uint8Array,
        content_hash: raw(frame.contentHash) as Uint8Array,
        state: ['none', 'pending', 'ready', 'failed'].indexOf(frame.state),
      });
    case 'dataServerRow': {
      const { server } = frame;
      const micros = (iso: string | null | undefined) =>
        iso ? BigInt(Date.parse(`${iso.slice(0, 19)}Z`)) * 1000n + BigInt(iso.slice(20, 26)) : null;
      return BinaryPacker.pack(schemes.dataServerRow, {
        id: raw(server.id) as Uint8Array,
        state: ['waiting_for_join', 'enrolled', 'revoked'].indexOf(server.state) + 1,
        added_at: micros(server.added_at) as bigint,
        name: server.name,
        confirmed_key_ids: server.confirmed_key_ids,
        enrolled_at: micros(server.enrolled_at),
        revoked_at: micros(server.revoked_at),
        last_contact_at: micros(server.last_contact_at),
        bundle_version: server.bundle_version == null ? null : BigInt(server.bundle_version),
        needs_new_enrolment: server.needs_new_enrolment ? true : null,
      });
    }
    case 'storageMachineRow': {
      const { machine } = frame;
      const micros = (iso: string | null) =>
        iso ? BigInt(Date.parse(`${iso.slice(0, 19)}Z`)) * 1000n + BigInt(iso.slice(20, 26)) : null;
      const size = (bytes: number | null) => (bytes === null ? null : BigInt(bytes));
      return BinaryPacker.pack(schemes.storageMachineRow, {
        id: raw(machine.id) as Uint8Array,
        account_id: raw(machine.account_id) as Uint8Array,
        state: ['waiting_for_join', 'joined', 'removed'].indexOf(machine.state) + 1,
        added_at: micros(machine.added_at) as bigint,
        name: machine.name,
        files: BigInt(machine.files),
        proven_files: BigInt(machine.proven_files),
        proven_bytes: BigInt(machine.proven_bytes),
        giving_back: BigInt(machine.giving_back),
        joined_at: micros(machine.joined_at),
        removed_at: micros(machine.removed_at),
        last_contact_at: micros(machine.last_contact_at),
        limit_bytes: size(machine.limit_bytes),
        used_bytes: size(machine.used_bytes),
        free_bytes: size(machine.free_bytes),
        needs_new_join: machine.needs_new_join ? true : null,
      });
    }
    case 'storageMachineGone':
      return BinaryPacker.pack(schemes.storageMachineGone, { id: raw(frame.id) as Uint8Array });
    case 'driveImport':
      return BinaryPacker.pack(schemes.driveImport, {
        run_id: raw(frame.runId) as Uint8Array,
        state:
          ['planning', 'running', 'paused', 'syncing', 'done', 'cancelled', 'failed'].indexOf(
            frame.state,
          ) + 1,
        failure:
          frame.failure === null
            ? 0
            : [
                'no_space',
                'quota_exceeded',
                'storage_full',
                'reconnect_needed',
                'disconnected',
                'target_in_vault',
                'target_not_a_folder',
                'tree_changed',
                'account_not_active',
                'listing_refused',
                'drive_too_large',
              ].indexOf(frame.failure) + 1,
        files_total: BigInt(frame.filesTotal),
        files_done: BigInt(frame.filesDone),
        bytes_total: BigInt(frame.bytesTotal),
        bytes_done: BigInt(frame.bytesDone),
        skipped: BigInt(frame.skipped),
        skipped_paths: frame.firstSkipped.map((file) => file.path),
        skipped_reasons: frame.firstSkipped.map((file) => file.reason),
        time_left_s: frame.timeLeftS,
        free_bytes: frame.freeBytes === null ? null : BigInt(frame.freeBytes),
      });
  }
}
