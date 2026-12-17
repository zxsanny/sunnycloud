import { describe, expect, it } from 'vitest';
import { hexOf, loadVectors } from '../../../tests/support/realtimeVectors';
import {
  decodeClientFrame,
  decodeServerFrame,
  encodeCloseShared,
  encodeOpenShared,
} from './frames';

const vectors = loadVectors();
const vector = (name: string) => {
  const found = vectors.get(name);
  if (!found) throw new Error(`no vector ${name}`);
  return found;
};
const folderId = '30313233-3435-3637-3839-3a3b3c3d3e3f';
const HASH = hexOf(Uint8Array.from({ length: 32 }, (_, i) => 0x20 + i));

describe('the frames of a shared folder: the vectors of the server', () => {
  it('encodes and decodes the frames that open and close a shared folder as the shared vectors do', () => {
    // Arrange
    const shareId = '40414243-4445-4647-4849-4a4b4c4d4e4f';
    const folderId = '30313233-3435-3637-3839-3a3b3c3d3e3f';

    // Act
    const opened = encodeOpenShared(shareId, folderId);
    const closed = encodeCloseShared(folderId);

    // Assert
    expect(hexOf(opened)).toBe(hexOf(vector('open_shared')));
    expect(hexOf(closed)).toBe(hexOf(vector('close_shared')));
    expect(decodeClientFrame(opened)).toEqual({
      ok: true,
      frame: { type: 'openShared', shareId, folderId },
    });
    expect(decodeClientFrame(closed)).toEqual({
      ok: true,
      frame: { type: 'closeShared', folderId },
    });
  });

  it('decodes the frames of a shared folder', () => {
    // Arrange

    // Act
    const frames = [
      'shared_opened',
      'shared_change_file',
      'shared_change_folder',
      'shared_gone',
      'shared_ended_folder_gone',
      'shared_thumb_ready',
    ].map((name) => {
      const result = decodeServerFrame(vector(name));
      return result.ok ? result.frame : result;
    });

    // Assert
    expect(frames).toEqual([
      { type: 'sharedOpened', folderId },
      {
        type: 'sharedChange',
        folderId,
        seq: 42n,
        nodeId: '01020304-0506-0708-090a-0b0c0d0e0f10',
        nodeKind: 'file',
        thumb: 'pending',
        name: 'IMG_0001.HEIC',
        revisionId: '50515253-5455-5657-5859-5a5b5c5d5e5f',
        size: 2345678n,
        contentHash: HASH,
        mediaType: 'image/heic',
      },
      {
        type: 'sharedChange',
        folderId,
        seq: 44n,
        nodeId: '03040506-0708-090a-0b0c-0d0e0f101112',
        nodeKind: 'folder',
        thumb: 'none',
        name: 'a',
        revisionId: null,
        size: null,
        contentHash: null,
        mediaType: null,
      },
      {
        type: 'sharedGone',
        folderId,
        nodeId: '02030405-0607-0809-0a0b-0c0d0e0f1011',
        seq: 43n,
      },
      { type: 'sharedEnded', folderId, reason: 2 },
      { type: 'sharedThumb', folderId, contentHash: HASH, state: 'ready' },
    ]);
  });
});
