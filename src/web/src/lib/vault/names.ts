import type { NodeView } from '$lib/api';
import { compareCodePoints, nameKey } from '$lib/files';
import type { OpenedName } from './protocol';

/** A row of the open vault folder. `label` is null when the name cannot be read: the entry was changed or damaged. */
export interface VaultEntry {
  node: NodeView;
  label: string | null;
}

/** The server puts the suffix of a conflict copy after the sealed name; a person expects it before the extension. */
export function labelOf(opened: OpenedName, kind: string): string {
  const { name, serverSuffix } = opened;
  const dot = kind === 'file' ? name.lastIndexOf('.') : -1;
  return dot > 0 ? name.slice(0, dot) + serverSuffix + name.slice(dot) : name + serverSuffix;
}

/** By name, as the files page lists them; what cannot be read comes last. The server can sort sealed names only. */
export function sortEntries(entries: VaultEntry[]): VaultEntry[] {
  return [...entries].sort((a, b) => {
    if (a.label === null || b.label === null)
      return Number(a.label === null) - Number(b.label === null);
    return (
      compareCodePoints(nameKey(a.label), nameKey(b.label)) ||
      compareCodePoints(a.node.node_id, b.node.node_id)
    );
  });
}

/** Whether the folder lists `name` already, also in another case. The server cannot see that. */
export function isTaken(entries: VaultEntry[], name: string, except?: string): boolean {
  const key = nameKey(name);
  return entries.some(
    ({ node, label }) => node.node_id !== except && label !== null && nameKey(label) === key,
  );
}
