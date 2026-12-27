import { treeOf, type ServerLimits } from '$lib/api';
import { UPLOAD_ERROR_TEXT, tooManyFilesText, uploadErrorText, type UploadError } from './errors';
import { FolderMaker, fileOf, folderOf, relativePathOf } from './folders';
import {
  MAX_INFLIGHT_FILES,
  MAX_SELECTION_FILES,
  refuse,
  remove,
  type EnqueueResult,
  type Group,
  type Job,
  MadeFiles,
  type MadeUpload,
  type JobProgress,
  type Refusal,
  type UploadSelection,
} from './jobs';
import { UploadQueue } from './queue.svelte';

/**
 * Refusals about the account or the target, not the file: every other file of the selection would get the same
 * answer, so the selection stops at the first one (16 §5; batch 150 review F3).
 */
const ACCOUNT_WIDE: UploadError[] = [
  'QuotaExceeded',
  'AccountNotActive',
  'NoAccess',
  'FreeSpaceFloor',
  'SessionCapReached',
];

/** The line of a selection that ended with some files refused, each on its own row. */
export function notUploadedText(count: number): string {
  return `${count} ${count === 1 ? 'file was' : 'files were'} not uploaded; each is listed with its reason.`;
}

/** One enqueued file waiting for room in the queue, or a selection of several files (or folders). */
type Intake = { kind: 'one'; job: Job } | { kind: 'group'; group: Group };

/**
 * `enqueueUpload`: a selection waits here and its files enter the queue only while fewer than `MAX_INFLIGHT_FILES`
 * are in flight, read one by one from the `FileList` or the drop. A selection of several files (or a folder) is one
 * row with "N of M"; its folders are created through the API before their files.
 */
export class SelectionQueue extends UploadQueue {
  // Plain collections: no template reads them (the rows are the `$state` the panel reads).
  /* eslint-disable svelte/prefer-svelte-reactivity */
  private readonly intake: Intake[] = [];
  private readonly groups = new Map<string, Group>();
  /* eslint-enable svelte/prefer-svelte-reactivity */
  /** A folder of the selection at the head is being created; taking resumes when it exists. */
  private waitingForFolder = false;

  /**
   * Queues `selection` for `parentId`. A `FileList` is read lazily, so pass it as it is. `emptyFolders` are relative
   * folder paths to create although no file goes into them (an empty folder dropped on the page). `shareId` is the
   * share that gives access to the target folder. `made`: the browser made the files.
   */
  async enqueueUpload(
    selection: UploadSelection,
    parentId: string,
    emptyFolders: string[] = [],
    shareId: string | null = null,
    made?: MadeUpload,
  ): Promise<EnqueueResult> {
    if (selection.length > MAX_SELECTION_FILES) {
      return refuse('TooManyFiles', tooManyFilesText(selection.length, MAX_SELECTION_FILES));
    }
    const limits = await this.loadLimits();
    if ('ok' in limits) return limits;
    if (selection.length === 0 && emptyFolders.length === 0) {
      made?.released();
      return { ok: true, value: [] };
    }
    const files = made && new MadeFiles(made);
    const first = selection.length === 1 && emptyFolders.length === 0 ? selection[0] : undefined;
    if (first !== undefined && relativePathOf(first) === '') {
      const job = this.newJob(fileOf(first), parentId, shareId, limits);
      job.made = files?.hold(job);
      this.addRow(job, 'queued');
      this.intake.push({ kind: 'one', job });
      this.pump();
      return { ok: true, value: [job.id] };
    }
    const group = this.newGroup(selection, parentId, emptyFolders, shareId);
    group.made = files?.hold(group);
    this.groups.set(group.id, group);
    this.intake.push({ kind: 'group', group });
    this.pump();
    return { ok: true, value: [group.id] };
  }

  override cancelUpload(id: string) {
    const group = this.groups.get(id);
    if (group) {
      this.cancelGroup(group);
      return;
    }
    const waiting = this.intake.find((entry) => entry.kind === 'one' && entry.job.id === id);
    if (waiting) {
      remove(this.intake, waiting);
      this.finish((waiting as { job: Job }).job, 'cancelled');
      return;
    }
    super.cancelUpload(id);
  }

  override dismiss(id: string) {
    const group = this.groups.get(id);
    if (group && ['queued', 'running'].includes(group.row.state)) return;
    const job = this.internal.get(id);
    super.dismiss(id);
    if (job && !this.internal.has(id)) job.made?.release(job);
    this.groups.delete(id);
  }

  protected override take() {
    const limits = this.limits;
    if (limits === null) return;
    while (!this.waitingForFolder && this.holding.size < MAX_INFLIGHT_FILES) {
      const head = this.intake[0];
      if (head === undefined) return;
      if (head.kind === 'one') {
        this.intake.shift();
        this.enter(head.job);
      } else if (!this.takeFrom(head.group, limits)) {
        this.intake.shift();
        this.closeIfEnded(head.group);
      }
    }
  }

  protected override moreToTake(): boolean {
    return this.intake.length > 0;
  }

  protected override settled(job: Job, state: 'done' | 'failed' | 'cancelled') {
    // A failed file with a row can be tried again.
    if (state !== 'failed' || job.file === null) job.made?.release(job);
    const group = job.group;
    if (group === undefined) return;
    group.open -= 1;
    const files = group.row.files;
    if (state === 'done' && files) {
      files.done += 1;
      group.row.bytesDone += job.size;
    }
    if (state === 'failed') {
      group.failed += 1;
      // A failed file has its own row and Retry from now on (unless the whole selection failed with it).
      job.group = undefined;
    }
    if (!this.rows.has(job.id)) this.internal.delete(job.id);
    this.closeIfEnded(group);
  }

  /** The page is going away or the Worker failed: no selection takes another file. */
  protected dropIntake(error: 'Network' | 'Failed') {
    for (const entry of this.intake.splice(0)) {
      if (entry.kind === 'one') this.failWith(entry.job, error);
      else this.failGroup(entry.group, refuse(error, UPLOAD_ERROR_TEXT[error]));
    }
    for (const group of this.groups.values()) {
      if (['queued', 'running'].includes(group.row.state)) {
        this.failGroup(group, refuse(error, UPLOAD_ERROR_TEXT[error]));
      }
    }
    this.waitingForFolder = false;
  }

  protected override failAllActive() {
    this.dropIntake('Failed');
    super.failAllActive();
  }

  /**
   * A refusal about the account ends the whole selection: no further file is taken, the files it holds are dropped,
   * and the selection's row carries the error. No row per file, and no `File` kept for a Retry. A refusal about the
   * file itself (name, size, folder gone) stays on that file's own row.
   */
  protected override failWith(job: Job, error: UploadError) {
    const group = job.group;
    if (group === undefined || !ACCOUNT_WIDE.includes(error)) {
      super.failWith(job, error);
      return;
    }
    this.holding.delete(job);
    this.failGroup(group, refuse(error, uploadErrorText(error, group.shareId)));
    this.dropHeld(group);
    // A large file of the selection already has its own row: it shows the error too.
    if (this.rows.has(job.id)) {
      super.failWith(job, error);
      return;
    }
    job.file = null;
    this.settled(job, 'failed');
  }

  /**
   * Moves the next file (or empty folder) of the group into the queue. False when the group has nothing left to
   * take; true when it took one or is now creating the folder of the next one.
   */
  private takeFrom(group: Group, limits: ServerLimits): boolean {
    if (group.cancelled) return false;
    const folder = group.emptyFolders[0];
    if (folder !== undefined) {
      if (group.folders.known(folder) === undefined) this.makeFolder(group, folder);
      else group.emptyFolders.shift();
      return true;
    }
    if (group.next >= group.items.length) return false;
    const item = group.items[group.next] as UploadSelection[number];
    const dir = folderOf(relativePathOf(item));
    const parentId = group.folders.known(dir);
    if (parentId === undefined) {
      this.makeFolder(group, dir);
      return true;
    }
    group.next += 1;
    const job = this.newJob(fileOf(item), parentId, group.shareId, limits);
    job.group = group;
    job.made = group.made?.hold(job);
    group.open += 1;
    group.row.state = 'running';
    if (job.small) this.internal.set(job.id, job);
    else this.addRow(job, 'queued');
    this.enter(job);
    return true;
  }

  private makeFolder(group: Group, dir: string) {
    this.waitingForFolder = true;
    group.row.state = 'running';
    void group.folders.ensure(dir).then(
      (made) => {
        this.waitingForFolder = false;
        if (!made.ok) this.failGroup(group, made);
        this.pump();
      },
      (cause: unknown) => {
        // The API client threw instead of returning a result: this selection fails, the next one goes on.
        console.error(`The folder "${dir}" of an upload could not be created.`, cause);
        this.waitingForFolder = false;
        const name = dir.slice(dir.lastIndexOf('/') + 1);
        this.failGroup(
          group,
          refuse(
            'Failed',
            `The folder "${name}" could not be created: ${UPLOAD_ERROR_TEXT.Failed}`,
          ),
        );
        this.pump();
      },
    );
  }

  /**
   * Nothing more of the group is sent: a folder could not be made, the account was refused, or the page went away.
   */
  private failGroup(group: Group, refusal: Refusal) {
    const row = group.row;
    if (!['done', 'failed', 'cancelled'].includes(row.state)) {
      row.state = 'failed';
      row.error = refusal.error.code;
      row.errorText = refusal.error.text;
    }
    this.stopTaking(group);
  }

  /** The queued files of the group send nothing, staged ones are not committed, running ones are aborted. */
  private cancelGroup(group: Group) {
    if (!['queued', 'running'].includes(group.row.state)) return;
    group.cancelled = true;
    group.row.state = 'cancelled';
    this.stopTaking(group);
    this.dropHeld(group);
    this.pump();
  }

  /** The group's files in the queue end now as not uploaded; one staging or sending blocks is aborted. */
  private dropHeld(group: Group) {
    for (const job of [...this.holding]) {
      if (job.group !== group) continue;
      job.cancelled = true;
      if (this.queuedSmall.includes(job) || this.queuedLarge.includes(job)) {
        remove(this.queuedSmall, job);
        remove(this.queuedLarge, job);
        this.finish(job, 'cancelled');
      } else if (this.pending.includes(job)) {
        remove(this.pending, job);
        this.finish(job, 'cancelled');
      } else if (!this.batch?.jobs.includes(job)) {
        // Staging or sending blocks: the Worker aborts it. A batch already on the wire ends with its answer.
        this.send({ type: 'cancel', job: job.id });
      }
    }
  }

  private stopTaking(group: Group) {
    group.next = group.items.length;
    group.emptyFolders.length = 0;
    const at = this.intake.findIndex((entry) => entry.kind === 'group' && entry.group === group);
    if (at !== -1) this.intake.splice(at, 1);
    this.closeIfEnded(group);
  }

  /**
   * Every file of the group was taken and has ended: the row ends too (a cancel or a failure already did it), as
   * failed when any file was refused.
   */
  private closeIfEnded(group: Group) {
    const taken = group.next >= group.items.length && group.emptyFolders.length === 0;
    if (!taken || group.open > 0) return;
    const row = group.row;
    if (row.state === 'queued' || row.state === 'running') {
      if (group.failed > 0) {
        row.state = 'failed';
        row.errorText = notUploadedText(group.failed);
      } else {
        row.state = 'done';
      }
    }
    // Nothing of the selection is held any more: the `FileList` can go.
    group.items = [];
    group.made?.release(group);
  }

  private newJob(file: File, parentId: string, shareId: string | null, limits: ServerLimits): Job {
    return {
      id: `up-${(this.counter += 1)}`,
      file,
      shareId,
      parentId,
      name: file.name,
      size: file.size,
      lastModified: file.lastModified,
      small: file.size <= limits.smallFileMax,
      accountId: this.deps.accountId?.() ?? null,
    };
  }

  private newGroup(
    items: UploadSelection,
    parentId: string,
    emptyFolders: string[],
    shareId: string | null,
  ): Group {
    const total = items.length;
    // A folder upload is named after its top folder; plain files only by their count.
    const firstPath =
      total > 0 ? relativePathOf(items[0] as UploadSelection[number]) : emptyFolders[0];
    const inFolder = total > 0 ? (firstPath ?? '').includes('/') : firstPath !== undefined;
    const top = inFolder ? ((firstPath ?? '').split('/').find(Boolean) ?? '') : '';
    const count = `${new Intl.NumberFormat('en-US').format(total)} ${total === 1 ? 'file' : 'files'}`;
    const id = `up-${(this.counter += 1)}`;
    this.jobs.push({
      id,
      direction: 'upload',
      name: top !== '' ? `${top} · ${count}` : count,
      parentId,
      size: 0,
      state: 'queued',
      phase: null,
      bytesDone: 0,
      lanes: 0,
      files: { done: 0, total },
    });
    const row = this.jobs[this.jobs.length - 1] as JobProgress;
    this.rows.set(id, row);
    return {
      id,
      row,
      shareId,
      items,
      next: 0,
      emptyFolders: emptyFolders.map((path) => path.split('/').filter(Boolean).join('/')),
      folders: new FolderMaker(treeOf(this.deps.api, shareId), parentId),
      open: 0,
      failed: 0,
      cancelled: false,
    };
  }
}
