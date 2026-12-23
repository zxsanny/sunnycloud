import { describe, expect, it } from 'vitest';
import { AddingRun } from './adding.svelte';
import type { VaultJob } from './types';

const job = (name: string): VaultJob =>
  ({ id: name, name, size: 1, direction: 'in', state: 'sending', bytesDone: 0 }) as VaultJob;

describe('the name of a run of added files (AZ-4778)', () => {
  it('is that of the file that got in, not of the one that failed after it', () => {
    // Arrange
    const run = new AddingRun();
    const [large, small] = [job('large.bin'), job('small.txt')];
    run.add(large);
    run.add(small);

    // Act
    run.added(small);
    run.leave(large, []);

    // Assert
    expect({ name: run.name, files: run.files, done: run.done }).toEqual({
      name: 'small.txt',
      files: 1,
      done: 1,
    });
  });
});
