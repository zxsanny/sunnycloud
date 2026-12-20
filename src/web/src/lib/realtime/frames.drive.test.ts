import { describe, expect, it } from 'vitest';
import { loadVectors } from '../../../tests/support/realtimeVectors';
import { decodeServerFrame } from './frames';

const vectors = loadVectors();
const vector = (name: string) => {
  const found = vectors.get(name);
  if (!found) throw new Error(`no vector ${name}`);
  return found;
};
const RUN_ID = '60616263-6465-6667-6869-6a6b6c6d6e6f';
/** Byte 17 is `state`, byte 18 `failure`: after the type byte and the 16 bytes of the run id. */
const STATE_AT = 17;

describe('DriveImport (AZ-4725): the vectors of the server', () => {
  it('decodes a running import with its counts, its skipped files, the time left and the free space', () => {
    // Arrange
    const bytes = vector('drive_import_running');

    // Act
    const decoded = decodeServerFrame(bytes);

    // Assert
    expect(decoded).toEqual({
      ok: true,
      frame: {
        type: 'driveImport',
        runId: RUN_ID,
        state: 'running',
        failure: null,
        filesTotal: 10,
        filesDone: 4,
        bytesTotal: 10_000,
        bytesDone: 4_000,
        skipped: 2,
        firstSkipped: [
          { path: 'Forms/Survey', reason: 'a Google Form cannot be exported' },
          { path: 'Звіт.pdf', reason: 'a shortcut' },
        ],
        timeLeftS: 62,
        freeBytes: 1_200_000_000_000,
      },
    });
  });

  it('decodes a failed import with the REST name of its failure and no time left', () => {
    // Arrange
    const bytes = vector('drive_import_failed_reconnect');

    // Act
    const decoded = decodeServerFrame(bytes);

    // Assert
    expect(decoded).toMatchObject({
      ok: true,
      frame: {
        state: 'failed',
        failure: 'reconnect_needed',
        firstSkipped: [],
        timeLeftS: null,
        freeBytes: 1_200_000_000_000,
      },
    });
  });

  it.each([
    ['state', STATE_AT, 0],
    ['state', STATE_AT, 8],
    ['failure', STATE_AT + 1, 11],
  ])('refuses a %s number outside the contract (byte %i = %i)', (field, at, value) => {
    // Arrange
    const bytes = Uint8Array.from(vector('drive_import_failed_reconnect'));
    bytes[at] = value;

    // Act
    const decoded = decodeServerFrame(bytes);

    // Assert
    expect(decoded).toEqual({
      ok: false,
      refusal: { reason: 'invalid_value', type: 0x25, field },
    });
  });

  it('refuses a cut DriveImport instead of throwing', () => {
    // Arrange
    const bytes = vector('drive_import_running').slice(0, 30);

    // Act
    const decoded = decodeServerFrame(bytes);

    // Assert
    expect(decoded).toMatchObject({ ok: false, refusal: { reason: 'malformed', type: 0x25 } });
  });
});
