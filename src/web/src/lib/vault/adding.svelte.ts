import type { VaultJob } from './types';

/** An empty file counts too, so that a run of empty files has a progress. */
const weight = (size: number) => size + 1;

/**
 * The files that go into the vault together, as one row of the panel: rows of their own would come and go with every
 * file. A run takes in what is added while it lasts and stays, as its result, until it is dismissed or the next begins.
 */
export class AddingRun {
  /** Files of the run without those that were refused or cancelled. */
  files = $state(0);
  done = $state(0);
  /** The name of the only file; of several files, their number. */
  private first = $state('');
  private last = '';
  private all = $state(0);
  private finished = $state(0);

  get name(): string {
    return this.files === 1 ? this.first : `${this.files} files`;
  }

  add({ name, size }: VaultJob) {
    if (this.files === this.done) this.clear();
    if (this.files === 0) this.first = name;
    this.files += 1;
    this.all += weight(size);
  }

  added({ name, size }: VaultJob) {
    this.last = name;
    this.done += 1;
    this.finished += weight(size);
  }

  /** The file does not get into the vault: refused, failed or cancelled. */
  leave({ size }: VaultJob, others: VaultJob[]) {
    this.files -= 1;
    this.all -= weight(size);
    const only = others.find((job) => job.direction === 'in' && job.state !== 'failed');
    // The one that is left is still on its way, or was the last to get in.
    if (this.files === 1) this.first = only?.name ?? this.last;
  }

  clear() {
    this.files = this.done = this.all = this.finished = 0;
    this.first = this.last = '';
  }

  /** 0 to 100. Encrypting a file is the first half of its way, sending it the second. */
  percent(active: VaultJob[], sent: (job: VaultJob) => number): number {
    if (this.all === 0) return 0;
    const under = active.reduce((sum, job) => {
      const share = job.state === 'sending' ? job.size + sent(job) : job.bytesDone;
      return sum + Math.min(job.size, share / 2);
    }, 0);
    return Math.min(100, ((this.finished + under) / this.all) * 100);
  }
}
