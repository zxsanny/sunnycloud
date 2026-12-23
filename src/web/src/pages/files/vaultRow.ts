/** The line under the vault's row on the Files page (drawing approved 2026-12-18). */
export const VAULT_HINT = 'Encrypted. Opens on the Vaults page';

/** Whether a vault's folder is among `nodes`: deleting it asks the vault's own question. */
export const hasVault = (nodes: { vault?: boolean }[]) => nodes.some((node) => node.vault === true);
