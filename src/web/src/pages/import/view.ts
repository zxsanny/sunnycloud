import type { GoogleDriveConnection, GoogleDriveImportRun } from '$lib/api';
import { formatBytes } from '$lib/format';
import type { DriveImportFrame, DriveSkippedFile } from '$lib/realtime';

export type RunState = GoogleDriveImportRun['state'];
export type RunFailure = NonNullable<GoogleDriveImportRun['failure']>;

/**
 * The run as the page shows it. The REST run is the first picture; from then on each pushed `DriveImport` frame is
 * the whole picture and replaces it (contract `google_drive_import.md` rule 11).
 */
export interface RunView {
  id: string;
  state: RunState;
  failure: RunFailure | null;
  filesTotal: number;
  filesDone: number;
  bytesTotal: number;
  bytesDone: number;
  skipped: number;
  firstSkipped: DriveSkippedFile[];
  freeBytes: number | null;
  /** Whole seconds; only a pushed frame of a copy under way has it. */
  timeLeftS: number | null;
}

export function fromRun(run: GoogleDriveImportRun): RunView {
  return {
    id: run.id,
    state: run.state,
    failure: run.failure,
    filesTotal: run.files_total,
    filesDone: run.files_done,
    bytesTotal: run.bytes_total,
    bytesDone: run.bytes_done,
    skipped: run.skipped,
    firstSkipped: run.first_skipped,
    freeBytes: run.free_bytes,
    timeLeftS: null,
  };
}

export function fromFrame(frame: DriveImportFrame): RunView {
  return {
    id: frame.runId,
    state: frame.state,
    failure: frame.failure,
    filesTotal: frame.filesTotal,
    filesDone: frame.filesDone,
    bytesTotal: frame.bytesTotal,
    bytesDone: frame.bytesDone,
    skipped: frame.skipped,
    firstSkipped: frame.firstSkipped,
    freeBytes: frame.freeBytes,
    timeLeftS: frame.timeLeftS,
  };
}

/** What the page is showing; `done` includes a run that keeps in sync (`syncing`). */
export type PageState =
  | 'loading'
  | 'feature-off'
  | 'not-connected'
  | 'reconnect-needed'
  | 'connected'
  | 'choosing'
  | 'planning'
  | 'running'
  | 'paused'
  | 'done';

export interface PageInput {
  /** The server has no Google client: the connection route answered `feature_off`. */
  featureOff: boolean;
  connection: GoogleDriveConnection | null;
  run: RunView | null;
  /** The person opened the form to choose what to copy. */
  choosing: boolean;
}

/** A run that is planning, running or paused shows its progress, whatever else the page holds. */
export function pageState({ featureOff, connection, run, choosing }: PageInput): PageState {
  if (featureOff) return 'feature-off';
  if (connection === null) return 'loading';
  if (connection.state === 'not_connected') return 'not-connected';
  if (connection.state === 'reconnect_needed') return 'reconnect-needed';
  switch (run?.state) {
    case 'planning':
    case 'running':
    case 'paused':
      return run.state;
    case 'syncing':
    case 'done':
      return choosing ? 'choosing' : 'done';
    default:
      return choosing ? 'choosing' : 'connected';
  }
}

export type Action =
  | 'connect'
  | 'reconnect'
  | 'choose'
  | 'start'
  | 'back'
  | 'pause'
  | 'resume'
  | 'cancel'
  | 'keep-in-sync'
  | 'import-again'
  | 'disconnect';

/**
 * The actions each state offers (AZ-4726 acceptance check 1). A finished run that no longer keeps in sync can be
 * followed by a new one; one that keeps in sync is still active, so its switch is turned off first.
 */
export function actionsOf(state: PageState, run: RunView | null): Action[] {
  switch (state) {
    case 'loading':
    case 'feature-off':
      return [];
    case 'not-connected':
      return ['connect'];
    case 'reconnect-needed':
      return ['reconnect', 'disconnect'];
    case 'connected':
      return ['choose', 'disconnect'];
    case 'choosing':
      return ['start', 'back'];
    case 'planning':
    case 'running':
      return ['pause', 'cancel', 'disconnect'];
    case 'paused':
      return ['resume', 'cancel', 'disconnect'];
    case 'done':
      return run?.state === 'syncing'
        ? ['keep-in-sync', 'disconnect']
        : ['keep-in-sync', 'import-again', 'disconnect'];
  }
}

const COUNT = new Intl.NumberFormat('en-GB');

function files(count: number): string {
  return `${COUNT.format(count)} ${count === 1 ? 'file' : 'files'}`;
}

/** "1,204 of 60,950 files · 12.3 GB of 397.0 GB". */
export function progressText(run: RunView): string {
  return (
    `${COUNT.format(run.filesDone)} of ${files(run.filesTotal)} · ` +
    `${formatBytes(run.bytesDone)} of ${formatBytes(run.bytesTotal)}`
  );
}

/** 0 to 100 by bytes, or by files when the run has no bytes (only Google Docs, say). */
export function percentDone(run: RunView): number {
  if (run.bytesTotal > 0) return (run.bytesDone / run.bytesTotal) * 100;
  if (run.filesTotal > 0) return (run.filesDone / run.filesTotal) * 100;
  return 0;
}

/** "About 2 h 5 min left", "About 4 min left", "Less than a minute left"; null when there is no pace yet. */
export function timeLeftText(seconds: number | null): string | null {
  if (seconds === null) return null;
  if (seconds < 60) return 'Less than a minute left';
  const minutes = Math.ceil(seconds / 60);
  if (minutes < 60) return `About ${minutes} min left`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest === 0 ? `About ${hours} h left` : `About ${hours} h ${rest} min left`;
}

/** The space check (decision D4: the job checks it before any copy): "This needs 398.0 GB. You have 1.2 TB free." */
export function spaceText(run: RunView): string | null {
  if (run.state === 'planning' || run.freeBytes === null) return null;
  return `This needs ${formatBytes(run.bytesTotal)}. You have ${formatBytes(run.freeBytes)} free.`;
}

/** "Google Drive import finished: 60,950 files, 397.0 GB. 50 skipped (see list)." */
export function finishText(run: RunView): string {
  const copied = `Google Drive import finished: ${files(run.filesDone)}, ${formatBytes(run.bytesDone)}.`;
  return run.skipped === 0 ? copied : `${copied} ${COUNT.format(run.skipped)} skipped (see list).`;
}

/** Why a run ended `failed`, in the person's words; the copied files stay in every case. */
export function failureText(run: RunView): string {
  switch (run.failure) {
    case 'no_space':
      return (
        `There is not enough space. This needs ${formatBytes(run.bytesTotal)}; there is ` +
        `${formatBytes(run.freeBytes ?? 0)} free.`
      );
    case 'quota_exceeded':
      return 'Your storage is full. Free some space or ask your administrator for more, then import again.';
    case 'storage_full':
      return "The server's disk is full. Ask your administrator, then import again.";
    case 'reconnect_needed':
      return 'Google no longer accepts the connection. Reconnect Google Drive, then import again.';
    case 'disconnected':
      return 'Google Drive was disconnected. The files copied so far stay.';
    case 'target_in_vault':
      return 'The target folder is in a vault. Choose a folder outside it.';
    case 'target_not_a_folder':
      return 'The target is a file, not a folder. Choose another name.';
    case 'tree_changed':
      return 'Your files changed while the import was being planned. Import again.';
    case 'account_not_active':
      return 'Your account is deactivated. Ask your administrator to turn it back on.';
    case 'listing_refused':
      return 'Google refused to list your Drive. Try again later.';
    case 'drive_too_large':
      return (
        'Your Google Drive is larger than this server imports at once, counting the files shared with you. ' +
        'The files copied so far stay.'
      );
    case null:
      return 'The import stopped. Import again.';
  }
}

export interface Notice {
  variant: 'success' | 'danger' | 'warning';
  title: string;
  text: string;
}

/**
 * Google's callback ends with a redirect to `/imports/google-drive?connected=1` or `?error=<reason>` (11's
 * `DRIVE_ROUTE`); null when the address carries neither.
 */
export function callbackOutcome(query: URLSearchParams): Notice | null {
  if (query.get('connected') === '1') {
    return { variant: 'success', title: 'Google Drive connected.', text: 'Choose what to copy.' };
  }
  const reason = query.get('error');
  if (reason === null || reason === '') return null;
  const nothing = 'Nothing was connected.';
  switch (reason) {
    case 'access_denied':
      return {
        variant: 'warning',
        title: 'Google Drive was not connected.',
        text: `${nothing} Access to Google Drive was not allowed.`,
      };
    case 'invalid_request':
      return {
        variant: 'danger',
        title: 'The connection request was not recognised.',
        text: `${nothing} It may have expired. Connect again.`,
      };
    case 'service_unavailable':
      return {
        variant: 'danger',
        title: 'Google could not be reached.',
        text: `${nothing} Try again in a moment.`,
      };
    case 'unauthenticated':
      return {
        variant: 'danger',
        title: 'Your session ended before Google answered.',
        text: `${nothing} Sign in and connect again.`,
      };
    default:
      return { variant: 'danger', title: 'Google Drive was not connected.', text: nothing };
  }
}
