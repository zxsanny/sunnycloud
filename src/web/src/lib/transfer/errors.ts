import type { Api } from '$lib/api';
import type { UnverifiedReason } from './downloadPlan';
import type {
  ArchiveFailure,
  DownloadFailure,
  Failure,
  LeftOutReason,
  LocalReason,
} from './protocol';

export type UploadError =
  | 'InvalidName'
  | 'QuotaExceeded'
  | 'SizeTooLarge'
  | 'SessionCapReached'
  | 'FreeSpaceFloor'
  | 'ParentNotFound'
  | 'AccountNotActive'
  | 'NoAccess'
  | 'TooManyFiles'
  | 'StagedCapReached'
  | 'VaultEntryNotEncrypted'
  | 'LinkFull'
  | 'CannotReceive'
  | 'FileUnreadable'
  | 'FileChanged'
  | 'UploadSessionGone'
  | 'Network'
  | 'Failed';

const BY_CODE: Record<string, UploadError> = {
  invalid_name: 'InvalidName',
  quota_exceeded: 'QuotaExceeded',
  size_too_large: 'SizeTooLarge',
  vault_file_too_large: 'SizeTooLarge',
  session_cap_exceeded: 'SessionCapReached',
  free_space_floor: 'FreeSpaceFloor',
  parent_not_found: 'ParentNotFound',
  parent_deleted: 'ParentNotFound',
  not_a_folder: 'ParentNotFound',
  account_not_active: 'AccountNotActive',
  staged_cap_reached: 'StagedCapReached',
  vault_entry_not_encrypted: 'VaultEntryNotEncrypted',
  upload_link_full: 'LinkFull',
  cannot_receive: 'CannotReceive',
};

export function uploadErrorOfCode(code: string): UploadError {
  return BY_CODE[code] ?? 'Failed';
}

const LOCAL: Record<LocalReason, UploadError> = {
  FileUnreadable: 'FileUnreadable',
  FileChanged: 'FileChanged',
  SessionGone: 'UploadSessionGone',
  BlockRetriesExhausted: 'Failed',
  RestartLimit: 'Failed',
  Internal: 'Failed',
};

/** A whole request refused with one of these: the share has ended, or the person may only view now. */
const NO_ACCESS = ['not_found', 'forbidden'];

export function uploadErrorOf(failure: Failure): UploadError {
  if (failure.kind === 'local') return LOCAL[failure.reason];
  if (failure.error.kind === 'network') return 'Network';
  return NO_ACCESS.includes(failure.error.code)
    ? 'NoAccess'
    : uploadErrorOfCode(failure.error.code);
}

export const UPLOAD_ERROR_TEXT: Record<UploadError, string> = {
  InvalidName: 'This file name is not allowed.',
  QuotaExceeded: 'Storage quota reached.',
  SizeTooLarge: 'This file is larger than the server accepts.',
  SessionCapReached: 'Too many uploads are open. Try again when some have finished.',
  FreeSpaceFloor: 'The server is almost out of disk space.',
  ParentNotFound: 'The folder no longer exists.',
  AccountNotActive: 'This account is not active.',
  NoAccess: 'You can no longer change files here.',
  TooManyFiles: 'Too many files in one selection.',
  StagedCapReached: 'The server holds too many uploads waiting to be committed.',
  VaultEntryNotEncrypted: 'This folder is in a vault. Add files to it on the Vaults page.',
  LinkFull: 'It does not fit into the space that is left in this link.',
  CannotReceive: 'Files cannot be received right now. Try again later.',
  FileUnreadable: 'The file could not be read. It may have been moved or deleted.',
  FileChanged: 'The file changed while it was uploading.',
  UploadSessionGone:
    'This upload expired on the server. Choose Retry to upload the file again from the start.',
  Network: 'The connection was lost.',
  Failed: 'The upload failed.',
};

/** Tells the whole app of a failure, but not of a full storage that is not the person's: the notice gives their own. */
export function reportFailure(api: Pick<Api, 'report'>, failure: Failure, shareId: string | null) {
  if (failure.kind !== 'api') return;
  if (shareId === null || failure.error.status !== 507) api.report(failure.error);
}

/** The text of an error; files in a shared folder count against the storage of its owner. */
export function uploadErrorText(error: UploadError, shareId: string | null): string {
  return error === 'QuotaExceeded' && shareId !== null
    ? 'The storage of the folder’s owner is full.'
    : UPLOAD_ERROR_TEXT[error];
}

/** Wording fixed by the design (16 section 5, "Selection limit"). */
export function tooManyFilesText(count: number, limit: number): string {
  const n = new Intl.NumberFormat('en-US');
  return `This selection has ${n.format(count)} files. The web client takes at most ${n.format(limit)} files at once. For larger folders use the desktop client.`;
}

/** A large upload that stopped but keeps its resume record: what the row says, and what to do next. */
export const STOPPED_TEXT = {
  PageHidden: 'Stopped when the tab closed. Select the same file to continue.',
  FileUnreadable:
    'Stopped: the file could not be read. It may have been changed, moved or deleted. Select the same file to continue.',
  FileChanged:
    'Stopped: the file changed while it was uploading. Select it again to upload it from the start.',
} as const;

export const CHANGED_SINCE_LAST_TIME_TEXT =
  'This file changed since last time, so it is uploading again from the start.';

export const DOWNLOAD_FAILURE_TEXT: Record<DownloadFailure, string> = {
  HashMismatch:
    'Not saved: the downloaded bytes did not match the file on the server, so no file was kept as good.',
  Forbidden: 'You cannot download this item.',
  NotFound: 'This item no longer exists.',
  HoldersOffline:
    'Not downloaded: the file lies on family computers that are off right now. It is safe; try again when they are on.',
  Network: 'The download did not finish. Nothing was kept as good.',
  SaveFailed: 'The file could not be written to the place you chose.',
  Cancelled: 'Cancelled',
  TooLarge:
    'Not downloaded: this browser cannot make a zip this large (over 2 GB). Choose fewer items, or use Chrome, Edge or the desktop app.',
  NothingSaved: 'Nothing was saved: none of the files could be downloaded.',
};

/** Why one item is not in the zip, after its name. */
export const LEFT_OUT_TEXT: Record<LeftOutReason, string> = {
  HoldersOffline: 'It lies on family computers that are off right now.',
  HashMismatch: 'The downloaded bytes did not match the file on the server.',
  Forbidden: 'You cannot download it.',
  NotFound: 'It no longer exists.',
  Vault: 'It is an encrypted vault. Download it on the Vaults page.',
  PathTooLong: 'Its folders are nested too deep for a zip file.',
};

const ARCHIVE_FAILURE_TEXT: Record<ArchiveFailure, string> = {
  NotAZip: 'This file is not a zip, or it is damaged.',
  Unsupported: 'This zip is packed or locked in a way that cannot be opened here.',
  Damaged: 'It is damaged in the zip. Leave it out to take the other files.',
  NeedsPassword: 'This zip is protected. Type its password.',
  WrongPassword: 'This password does not open the zip.',
  HoldersOffline: LEFT_OUT_TEXT.HoldersOffline,
  HashMismatch: LEFT_OUT_TEXT.HashMismatch,
  Forbidden: 'You may not read it any more.',
  NotFound: LEFT_OUT_TEXT.NotFound,
  Vault: 'It is an encrypted vault, which cannot go into a zip.',
  PathTooLong: LEFT_OUT_TEXT.PathTooLong,
  Network: 'The connection was lost. Try again.',
  SaveFailed: 'The browser has no room for it, or could not write it.',
  Cancelled: 'Cancelled',
  TooLarge: 'The browser has no room for this much. Choose fewer files.',
  NothingSaved: 'None of the files could be read.',
};

/** Why a zip was not read or made, with the file it is about. */
export function archiveFailureText(reason: ArchiveFailure, path?: string): string {
  const about = path !== undefined && reason !== 'WrongPassword' && reason !== 'NeedsPassword';
  return about ? `“${path}”: ${ARCHIVE_FAILURE_TEXT[reason]}` : ARCHIVE_FAILURE_TEXT[reason];
}

/** The line under a download that finished without a check (wording of the mockup `web-files.html`). */
export function unverifiedText(reason: UnverifiedReason, max: number): string {
  switch (reason) {
    case 'OverBrowserVerifyLimit':
      return `Saved by the browser without a check (over ${Math.round(max / 1024 ** 3)} GB in this browser).`;
    case 'NoVerifiedPathInBrowser':
      return 'Saved by the browser without a check (this browser cannot check downloads).';
    case 'NotEnoughBrowserStorage':
      return 'Saved by the browser without a check (this browser has no room to check it).';
    case 'NoServerHash':
      return 'Saved by the browser without a check (the server gives no file hash for this link).';
  }
}

export const VERIFIED_TEXT = 'Downloaded and checked in the browser.';
export const PARTLY_TEXT = 'Saved, but these items are not in the zip:';
