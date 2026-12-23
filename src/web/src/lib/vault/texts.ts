import { formatBytes } from '$lib/format';
import type { VaultFailure } from './protocol';

const DAMAGED_FILE = 'This file was changed or damaged on the server. Nothing was saved.';
const DAMAGED_VAULT =
  'The vault could not be opened: its data on the server was changed or damaged. Ask the person who runs the server.';

const TEXTS: Record<string, string> = {
  TooShort: 'Use at least 12 characters.',
  TooWeak: 'Too easy to guess. Add more words, or use the suggested one.',
  WrongPassphraseOrTampered: 'This passphrase does not open the vault.',
  RecoveryKeyInvalid: 'This is not a complete recovery key. Check it for a typing error.',
  HeaderMalformed: DAMAGED_VAULT,
  HeaderAuthFailed: DAMAGED_VAULT,
  KeyCommitmentMismatch: DAMAGED_VAULT,
  ParamsOutOfBounds: DAMAGED_VAULT,
  UnknownVersion: 'This vault was made by a newer version. Reload the page, or update the server.',
  OutOfMemory: 'This browser does not have enough free memory. Close some tabs and try again.',
  WorkerFailed: 'The vault could not start in this browser. Reload the page.',
  Closed: 'The vault was locked.',
  NameRejected: 'The name of this item was changed or damaged on the server. It cannot be opened.',
  ChunkAuthFailed: DAMAGED_FILE,
  WrappedKeyRejected: DAMAGED_FILE,
  LengthMismatch: DAMAGED_FILE,
  ChunkSize: DAMAGED_FILE,
  Truncated: DAMAGED_FILE,
  TrailingData: DAMAGED_FILE,
  HashMismatch: DAMAGED_FILE,
  FileUnreadable: 'The file could not be read. It may have been moved or deleted.',
  Network: 'The connection was lost.',
  Forbidden: 'You cannot open this item.',
  NotFound: 'This item no longer exists.',
  HoldersOffline: 'The computer that holds this file is offline.',
  ShareEnded: 'This vault is not shared with you any more.',
  PathTooLong: 'Its folders are nested too deep for a zip file.',
  SaveFailed: 'The file could not be written to the place you chose.',
};

const NAME_RULES: Record<string, string> = {
  Empty: 'Type a name first.',
  Slash: 'A name cannot contain a slash (/).',
  Control: 'A name cannot contain control characters.',
  Dots: 'This name is not allowed.',
  TooLong: 'This name is too long.',
};

export function failureText({ code, detail }: VaultFailure): string {
  if (code === 'TooLarge' && typeof detail === 'number') return tooLargeText(detail);
  if (code === 'NameTooLong') {
    return `This name is too long: a name in the vault can have up to ${detail} bytes (about ${detail} Latin letters).`;
  }
  if (code === 'NameNotAllowed') return NAME_RULES[String(detail)] ?? 'This name is not allowed.';
  return TEXTS[code] ?? 'Something went wrong. Try again.';
}

/** Why one item is not in the zip of the whole vault. */
export function leftOutText(code: string): string {
  if (TEXTS[code] === DAMAGED_FILE) return 'Changed or damaged on the server.';
  if (code === 'NameRejected') return 'Its name was changed or damaged on the server.';
  return failureText({ code });
}

/** The limit is a round number of binary megabytes (100 MiB). As `100 MB` it is easier to read, and never too much. */
export function limitText(limit: number): string {
  const whole = Math.floor(limit / (1024 * 1024));
  return whole > 0 ? `${whole} MB` : formatBytes(limit);
}

export const NOT_OPEN_TEXT = 'The folder was not open yet. Add the file again.';

export function tooLargeText(limit: number, size?: number): string {
  const own = size === undefined ? '' : `It is ${formatBytes(size)}. `;
  return `${own}A file in the vault can be up to ${limitText(limit)}.`;
}

/** Why the vault could not come back from the trash, by the server's problem code. */
export function trashRestoreText(code: string): string {
  if (code === 'not_found')
    return 'The vault was deleted together with the folder above it. Restore that folder in the Trash.';
  if (code === 'quota_exceeded')
    return 'There is not enough free storage to restore the vault. Free some space and try again.';
  return 'The vault could not be restored. Try again.';
}
