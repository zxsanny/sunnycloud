import { describe, expect, it } from 'vitest';
import type { StorageMachine } from '$lib/api';
import { applyPushed, joinCommand, stateText } from './lentMachines.svelte';

const machine = (over: Partial<StorageMachine> = {}): StorageMachine => ({
  id: 'a',
  account_id: 'p',
  name: 'nas',
  state: 'joined',
  added_at: '2026-12-01T09:00:00Z',
  joined_at: '2026-12-01T10:00:00Z',
  removed_at: null,
  last_contact_at: '2026-12-05T10:30:00Z',
  limit_bytes: 500,
  used_bytes: 100,
  free_bytes: 400,
  files: 3,
  proven_files: 3,
  proven_bytes: 100,
  giving_back: 0,
  needs_new_join: false,
  ...over,
});

describe('the lent computers of a page', () => {
  it('takes a pushed row in place, a new one at the end, and drops one that is gone', () => {
    // Arrange
    const list = [machine(), machine({ id: 'b' })];
    const changed = machine({ proven_files: 1 });
    const added = machine({ id: 'c' });

    // Act
    const after = [
      { type: 'storageMachineRow' as const, machine: changed },
      { type: 'storageMachineRow' as const, machine: added },
      { type: 'storageMachineGone' as const, id: 'b' },
    ].reduce(applyPushed, list);

    // Assert
    expect(after).toEqual([changed, added]);
  });

  it('says what each computer is doing, a removal and a needed join before anything else', () => {
    // Arrange
    const cases = [
      machine(),
      machine({ proven_files: 1 }),
      machine({ limit_bytes: null }),
      machine({ state: 'waiting_for_join' }),
      machine({ needs_new_join: true }),
      machine({ state: 'removed', needs_new_join: true }),
      machine({ state: 'removed', giving_back: 1 }),
      machine({ state: 'removed', giving_back: 12 }),
    ];

    // Act
    const texts = cases.map(stateText);

    // Assert
    expect(texts).toEqual([
      'Up to date',
      'Getting copies',
      'Joined',
      'Waiting for its join code',
      'Must join again with a new code',
      'Removed. Asked to erase its copies when it is next on',
      'Leaving. It must stay on until it has sent 1 file back to the server',
      'Leaving. It must stay on until it has sent 12 files back to the server',
    ]);
  });

  it('gives one command with the server of the page, and the code never as an argument', () => {
    // Arrange
    const origin = 'https://cloud.example.org';

    // Act
    const command = joinCommand(origin, 'sc_smj_ONCE');

    // Assert
    expect(command).toBe(
      `SC_JOIN_CODE='sc_smj_ONCE' bash -c "$(curl -fsSL ${origin}/lend/lend.sh)" lend ${origin}`,
    );
  });
});
