import type { NodeView } from '$lib/api';
import { FolderNames, savedName } from '$lib/transfer';

/** The zip format makes guessing cheap (1,000 rounds), so the length has to make up for it. */
export const MIN_PASSWORD = 12;

/** Why a password cannot protect a new zip; undefined for a good one. */
export function passwordProblem(password: string): string | undefined {
  if (password.length < MIN_PASSWORD) return `Use at least ${MIN_PASSWORD} characters.`;
  // Programs disagree on how other letters become bytes, and then the right password does not open the zip.
  if (!/^[\x20-\x7e]+$/.test(password))
    return 'Use only Latin letters, digits and signs, so that every program can open the zip.';
  return undefined;
}

/** The name the dialog starts with: the only item's, or "Archive", and one that no loaded item has. */
export function newZipName(nodes: NodeView[], items: NodeView[]): string {
  const names = new FolderNames();
  for (const { name } of items) names.free(name, 'folder');
  const [only] = nodes;
  const base = nodes.length === 1 && only ? only.name : 'Archive';
  const stem =
    only?.kind === 'file' && nodes.length === 1 ? base.replace(/(.)\.[^.]+$/, '$1') : base;
  return names.free(savedName(`${stem}.zip`, 'file'), 'file');
}
