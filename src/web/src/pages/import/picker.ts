// The Drive folder picker's logic (AZ-4731), with no I/O: the trail of folders the person stepped into, the folders
// they ticked, and the start body. The page reads each step from the server; nothing here asks it anything.

import type { GoogleDriveFolder, GoogleDriveImportStart } from '$lib/api';

export type CopyMode = 'whole' | 'chosen';

/** The folders stepped into, from the top of My Drive (an empty trail). */
export type Trail = GoogleDriveFolder[];

/** The id the next listing asks for: none at the top of My Drive. */
export function parentOf(trail: Trail): string | undefined {
  return trail[trail.length - 1]?.id;
}

export function stepIn(trail: Trail, folder: GoogleDriveFolder): Trail {
  return [...trail, folder];
}

/** Back to the folder at `at` in the trail; -1 is the top of My Drive. */
export function stepBack(trail: Trail, at: number): Trail {
  return trail.slice(0, Math.max(at + 1, 0));
}

export function isTicked(ticked: GoogleDriveFolder[], folder: GoogleDriveFolder): boolean {
  return ticked.some((item) => item.id === folder.id);
}

/** Ticks an unticked folder, unticks a ticked one; the order of ticking is kept. */
export function toggle(
  ticked: GoogleDriveFolder[],
  folder: GoogleDriveFolder,
): GoogleDriveFolder[] {
  return isTicked(ticked, folder)
    ? ticked.filter((item) => item.id !== folder.id)
    : [...ticked, folder];
}

export interface Choices {
  mode: CopyMode;
  ticked: GoogleDriveFolder[];
  includeShared: boolean;
  target: string;
}

/** Why Start cannot be pressed yet; undefined when it can. */
export function startBlocked(choices: Choices): string | undefined {
  if (choices.target.trim() === '') return 'Name a folder to copy into.';
  if (choices.mode === 'chosen' && choices.ticked.length === 0) return 'Tick at least one folder.';
  return undefined;
}

/** The start body: the whole Drive sends no folders. */
export function startBody(choices: Choices): GoogleDriveImportStart {
  const body: GoogleDriveImportStart = {
    target: choices.target.trim(),
    include_shared: choices.includeShared,
    keep_in_sync: true,
  };
  if (choices.mode === 'chosen') body.folders = choices.ticked.map((folder) => folder.id);
  return body;
}
