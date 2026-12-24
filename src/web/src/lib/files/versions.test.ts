import { describe, expect, it } from 'vitest';
import type { FileVersion } from '$lib/api';
import { foldVersions } from './versions.svelte';

/** A version saved this many minutes before noon. */
function saved(minutesAgo: number, author: string | null = null): FileVersion {
  const at = new Date(Date.UTC(2026, 11, 24, 12) - minutesAgo * 60_000).toISOString();
  return {
    revision_id: `${author ?? 'owner'}-${minutesAgo}`,
    size: 1,
    created_at: at,
    kept_until: at,
    author: author === null ? null : { account_id: author, name: author },
    through_upload_link: false,
  };
}
const idsOf = (versions: FileVersion[]) =>
  foldVersions(versions).map((sitting) => sitting.map((version) => version.revision_id));

describe('the saves of one sitting', () => {
  it('are together up to ten minutes before the newest of them', () => {
    // Act
    const sittings = idsOf([saved(0), saved(6), saved(10), saved(11), saved(20)]);

    // Assert
    expect(sittings).toEqual([
      ['owner-0', 'owner-6', 'owner-10'],
      ['owner-11', 'owner-20'],
    ]);
  });

  it('do not take in a version that a visitor sent', () => {
    // Arrange
    const received = { ...saved(1), through_upload_link: true };

    // Act
    const sittings = idsOf([saved(0), received, saved(2)]);

    // Assert
    expect(sittings).toHaveLength(3);
  });

  it('end where another person saved', () => {
    // Act
    const sittings = idsOf([saved(0, 'kim'), saved(1), saved(2, 'kim'), saved(3, 'kim')]);

    // Assert
    expect(sittings).toEqual([['kim-0'], ['owner-1'], ['kim-2', 'kim-3']]);
  });
});
