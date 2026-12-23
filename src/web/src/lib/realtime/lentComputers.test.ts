import { describe, expect, it, vi } from 'vitest';
import { hexOf, loadVectors } from '../../../tests/support/realtimeVectors';
import { connectLive, frame, hex, installClientHooks, rig, settle } from './client.test-support';
import { decodeServerFrame, encodeWatchStorageMachines } from './frames';

installClientHooks();

const vectors = loadVectors();
const vector = (name: string) => vectors.get(name) ?? new Uint8Array();

describe('lent computers on the realtime channel (AZ-4745)', () => {
  it('asks for the own, for everybody’s and for a stop as the shared vectors do', () => {
    // Arrange

    // Act
    const asked = (['own', 'all', null] as const).map((whose) =>
      hexOf(encodeWatchStorageMachines(whose)),
    );

    // Assert
    expect(asked).toEqual(
      ['own', 'all', 'stop'].map((name) => hexOf(vector(`watch_storage_machines_${name}`))),
    );
  });

  it('decodes a row to the item the REST list gives', () => {
    // Arrange

    // Act
    const decoded = decodeServerFrame(vector('storage_machine_row_joined'));

    // Assert
    expect(decoded).toMatchObject({
      ok: true,
      frame: {
        machine: {
          name: 'Вітальня',
          state: 'joined',
          files: 3,
          proven_files: 2,
          joined_at: '2025-12-06T05:48:20.000000Z',
          removed_at: null,
          limit_bytes: 500_000_000_000,
          needs_new_join: false,
        },
      },
    });
  });

  it('hands rows and goodbyes to the page that watches, and to nobody after it left', async () => {
    // Arrange
    const r = rig();
    const listener = vi.fn();
    r.client.watchStorageMachines({ whose: 'own', listener });
    const socket = await connectLive(r);

    // Act
    socket.deliver(frame('storage_machine_row_waiting'));
    socket.deliver(frame('storage_machine_gone'));
    await settle();
    r.client.watchStorageMachines(null);
    socket.deliver(frame('storage_machine_row_waiting'));
    await settle();

    // Assert
    expect(listener.mock.calls.map(([pushed]) => pushed.type)).toEqual([
      'storageMachineRow',
      'storageMachineGone',
    ]);
    expect(r.log).toContain(`send ${hex(encodeWatchStorageMachines('own'))}`);
    expect(r.log.at(-1)).toBe(`send ${hex(encodeWatchStorageMachines(null))}`);
  });
});
