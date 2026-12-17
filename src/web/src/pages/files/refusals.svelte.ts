import type { ApiError } from '$lib/api';

export type Action = 'rename' | 'move' | 'delete';

/** The server's refusals in words, per action. A fault the app already reports (server, network, session) has no entry. */
const TEXTS: Record<Action, Record<string, string>> = {
  rename: {
    name_conflict: 'A file or folder with this name already exists here.',
    invalid_name: 'This name is not allowed.',
    not_found: 'This item no longer exists.',
    parent_deleted: 'This folder was deleted.',
    forbidden: 'You cannot rename this item.',
    vault_entry_not_encrypted: 'This item is in the vault. Rename it on the Vault page.',
  },
  move: {
    name_conflict: 'That folder already has an item with this name.',
    cycle: 'A folder cannot be moved into itself.',
    vault_boundary: 'Items cannot be moved into or out of the vault.',
    not_found: 'This item or that folder no longer exists.',
    parent_deleted: 'That folder was deleted.',
    not_a_folder: 'That is not a folder.',
    forbidden: 'You cannot move this item.',
  },
  delete: {
    edited_since: 'This file changed elsewhere. Reload the folder and try again.',
    not_found: 'This item no longer exists.',
    forbidden: 'You cannot delete this item.',
  },
};

const FALLBACK: Record<Action, string> = {
  rename: 'The item could not be renamed.',
  move: 'The item could not be moved.',
  delete: 'The item could not be deleted.',
};

export function refusalText(action: Action, error: ApiError): string {
  return TEXTS[action][error.code] ?? FALLBACK[action];
}

/**
 * The last refusal of each row of the open folder, by node id. Kept outside the rows, because the virtual list
 * drops a row's component when it scrolls out of view; the page clears it when another folder opens.
 */
class RowRefusals {
  byId = $state<Record<string, string>>({});

  set(id: string, text: string) {
    this.byId[id] = text;
  }

  clear(id?: string) {
    if (id === undefined) this.byId = {};
    else delete this.byId[id];
  }
}

export const rowRefusals = new RowRefusals();
