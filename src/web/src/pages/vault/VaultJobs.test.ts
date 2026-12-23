import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { vault, type ZipRun } from '$lib/vault';
import VaultJobs from './VaultJobs.svelte';

afterEach(() => {
  vault.zip.run = null;
  vault.jobs = [];
});

const run = (extra: Partial<ZipRun>): ZipRun => ({
  name: 'Family.zip',
  phase: 'running',
  bytesDone: 3_000_000,
  size: 12_000_000,
  filesDone: 1,
  files: 4,
  leftOut: [],
  ...extra,
});

describe('the panel of the vault: the zip of the whole vault (AZ-4759)', () => {
  it('shows one bar for the download and one for the zip, each with its numbers', () => {
    // Arrange
    vault.zip.run = run({});

    // Act
    render(VaultJobs);

    // Assert
    const bar = (name: string) => screen.getByRole('progressbar', { name });
    expect(bar('Downloading Family.zip')).toHaveAttribute('aria-valuenow', '25');
    expect(bar('Zipping Family.zip')).toHaveAttribute('aria-valuenow', '25');
    expect(screen.getByText('1 of 4 files')).toBeInTheDocument();
    expect(screen.getByText('Keep this page open until it is saved.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Cancel Family.zip' })).toBeInTheDocument();
  });

  it('says what was left out at the end, until it is dismissed', async () => {
    // Arrange
    vault.zip.run = run({
      phase: 'saved',
      filesDone: 3,
      files: 3,
      leftOut: [{ path: 'Trips/plan.pdf', reason: 'Changed or damaged on the server.' }],
    });
    render(VaultJobs);

    // Act
    const status = screen.getByRole('status').textContent?.trim();
    const left = within(screen.getByRole('list', { name: 'Left out of the zip' }));
    const row = left.getByRole('listitem').textContent;
    await userEvent.click(screen.getByRole('button', { name: 'Dismiss Family.zip' }));

    // Assert
    expect(status).toBe('Saved · 3 files, 1 left out');
    expect(row).toBe('Trips/plan.pdf: Changed or damaged on the server.');
    expect(screen.queryByRole('complementary')).toBeNull();
  });
});
