import { describe, expect, it } from 'vitest';
import { hexOf, loadVectors } from '../../../tests/support/realtimeVectors';
import { decodeClientFrame, decodeServerFrame, encodeWatchDataServers, rfc3339 } from './frames';

const vectors = loadVectors();
const vector = (name: string) => {
  const found = vectors.get(name);
  if (!found) throw new Error(`no vector ${name}`);
  return found;
};
const idOf = (start: number) => {
  const h = hexOf(Uint8Array.from({ length: 16 }, (_, i) => start + i));
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
};

describe('the data server frames of the admin page: the vectors of the server', () => {
  it('encodes the start and the stop of a watch as the shared vectors do', () => {
    // Arrange

    // Act
    const start = encodeWatchDataServers(true);
    const stop = encodeWatchDataServers(false);

    // Assert
    expect(hexOf(start)).toBe(hexOf(vector('watch_data_servers_start')));
    expect(hexOf(stop)).toBe(hexOf(vector('watch_data_servers_stop')));
    expect(decodeClientFrame(start)).toEqual({
      ok: true,
      frame: { type: 'watchDataServers', watch: true },
    });
  });

  it('decodes each data server row to the item the REST list gives for it', () => {
    // Arrange
    const waiting = {
      id: idOf(0x02),
      name: 'Backup',
      state: 'waiting_for_join',
      added_at: '2025-12-06T05:46:40.000000Z',
      enrolled_at: null,
      revoked_at: null,
      last_contact_at: null,
      bundle_version: null,
      confirmed_key_ids: [],
      needs_new_enrolment: false,
    };

    // Act
    const servers = [
      'data_server_row_active',
      'data_server_row_waiting',
      'data_server_row_revoked_must_enrol',
    ].map((name) => {
      const decoded = decodeServerFrame(vector(name));
      return decoded.ok && decoded.frame.type === 'dataServerRow' ? decoded.frame.server : decoded;
    });

    // Assert
    expect(servers).toEqual([
      {
        ...waiting,
        id: idOf(0x01),
        name: 'zxstation',
        state: 'enrolled',
        enrolled_at: '2025-12-06T05:48:20.000000Z',
        last_contact_at: '2025-12-06T05:50:00.000000Z',
        bundle_version: 3,
        confirmed_key_ids: [1, 2],
      },
      waiting,
      {
        ...waiting,
        id: idOf(0x03),
        name: 'Офіс',
        state: 'revoked',
        enrolled_at: '2025-12-06T05:48:20.000000Z',
        revoked_at: '2025-12-06T05:51:40.000000Z',
        last_contact_at: '2025-12-06T05:50:00.000000Z',
        bundle_version: 1,
        confirmed_key_ids: [1],
        needs_new_enrolment: true,
      },
    ]);
  });

  it('refuses a cut or overlong data server row', () => {
    // Arrange

    // Act
    const refused = [
      'bad_server_data_server_row_truncated',
      'bad_server_data_server_row_trailing_byte',
    ].map((name) => decodeServerFrame(vector(name)).ok);

    // Assert
    expect(refused).toEqual([false, false]);
  });

  it('refuses a row whose state is no state of a data server', () => {
    // Arrange
    const row = Uint8Array.from(vector('data_server_row_waiting'));
    row[17] = 4;

    // Act
    const decoded = decodeServerFrame(row);

    // Assert
    expect(decoded).toEqual({
      ok: false,
      refusal: { reason: 'invalid_value', type: 0x70, field: 'state' },
    });
  });

  it('writes a time before 1970 and one with microseconds as the REST API does', () => {
    // Arrange

    // Act
    const times = [rfc3339(1_765_000_000_123_456n), rfc3339(-1n)];

    // Assert
    expect(times).toEqual(['2025-12-06T05:46:40.123456Z', '1969-12-31T23:59:59.999999Z']);
  });
});
