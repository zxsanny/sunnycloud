import { describe, expect, it } from 'vitest';
import type { components } from './generated/schema';
import { serverLimitsOf } from './limits';

type ServerInfo = components['schemas']['ServerInfo'];
const MIB = 1024 * 1024;

/** A server answer; the schema pins block_size and small_file_max to 2 MiB, so other values need the cast. */
function info(overrides: Record<string, unknown> = {}): ServerInfo {
  return {
    api_versions: ['v1'],
    batch_max_entries: 100,
    block_size: 2 * MIB,
    longpoll_max_wait: 60,
    max_lanes: 4,
    max_staged_per_account: 500,
    min_client_version: '0.0.0',
    small_file_max: 2 * MIB,
    ...overrides,
  } as unknown as ServerInfo;
}

describe('ServerLimits: what the server says wins over the build defaults (AC-7)', () => {
  it('uses the lanes of the server when it allows fewer than the web default of 4', () => {
    // Act
    const limits = serverLimitsOf(info({ max_lanes: 3 }));

    // Assert
    expect(limits.lanes).toBe(3);
    expect(limits.uploadsEnabled).toBe(true);
  });

  it('never uses more than the web default of 4 lanes, and at least one', () => {
    // Act
    const many = serverLimitsOf(info({ max_lanes: 16 }));
    const none = serverLimitsOf(info({ max_lanes: 0 }));

    // Assert
    expect(many.lanes).toBe(4);
    expect(none.lanes).toBe(1);
  });

  it('takes the small-file limit, batch size and staged cap from the server', () => {
    // Act
    const limits = serverLimitsOf(
      info({ small_file_max: MIB, batch_max_entries: 7, max_staged_per_account: 9 }),
    );

    // Assert
    expect(limits).toMatchObject({ smallFileMax: MIB, batchMaxEntries: 7, maxStagedPerAccount: 9 });
  });

  it('switches uploads off when the server block size is not 2 MiB', () => {
    // Act
    const limits = serverLimitsOf(info({ block_size: 4 * MIB }));

    // Assert
    expect(limits.blockSize).toBe(4 * MIB);
    expect(limits.uploadsEnabled).toBe(false);
  });
});
