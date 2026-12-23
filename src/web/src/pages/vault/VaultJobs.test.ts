import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { vault, type VaultJob, type ZipRun } from '$lib/vault';
import VaultJobs from './VaultJobs.svelte';

afterEach(() => {
  vault.zip.run = null;
  vault.jobs = [];
  vault.adding.clear();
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

const incoming = (name: string, extra: Partial<VaultJob> = {}): VaultJob => ({
  id: name,
  name,
  parentId: 'root',
  direction: 'in',
  state: 'waiting',
  size: 99,
  bytesDone: 0,
  ...extra,
});

describe('the panel of the vault: files being added (AZ-4778)', () => {
  it('is one row with one bar, whatever the number of files, and stays as the result', async () => {
    // Arrange
    const jobs = ['a', 'b', 'c', 'd'].map((name) => incoming(name));
    jobs.forEach((job) => vault.adding.add(job));
    vault.jobs = jobs.slice(1).map((job, at) => ({
      ...job,
      ...(at === 0 ? { state: 'encrypting' as const, bytesDone: 99 } : {}),
    }));
    vault.adding.added(jobs[0]!);
    render(VaultJobs);

    // Act
    const rows = screen.getAllByRole('listitem').length;
    const value = screen.getByRole('progressbar').getAttribute('aria-valuenow');
    const text = screen.getByText('1 of 4 added');
    jobs.slice(1).forEach((job) => vault.adding.added(job));
    vault.jobs = [];
    await tick();

    // Assert: one file of four, and half the way of the second.
    expect(rows).toBe(1);
    expect(value).toBe('37');
    expect(text).toHaveTextContent('Added to the vault');
    expect(screen.getByRole('status')).toHaveTextContent('4 files added to the vault');
    await userEvent.click(screen.getByRole('button', { name: 'Dismiss 4 files' }));
    expect(screen.queryByRole('complementary')).toBeNull();
  });

  it('lists refused files under it and clears their messages together', async () => {
    // Arrange
    vault.adding.add(incoming('c'));
    vault.jobs = [
      incoming('a', { state: 'failed', error: 'Too long.' }),
      incoming('b', { state: 'failed', error: 'Too long.' }),
      incoming('c'),
    ];
    render(VaultJobs);

    // Act
    const rows = screen.getAllByRole('listitem').map((item) => item.textContent?.trim());
    await userEvent.click(screen.getByRole('button', { name: 'Clear messages' }));

    // Assert
    expect(rows[0]).toMatch(/^c/);
    expect(rows[1]).toMatch(/^a was not added\./);
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByRole('progressbar', { name: 'Adding c' })).toBeInTheDocument();
  });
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
