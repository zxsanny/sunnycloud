import type * as VaultCore from '$vault-wasm/vault_core';

/** Fresh random bytes for one call of the vault core, from the browser's secure generator and nowhere else. */
export function randomFor(core: Pick<typeof VaultCore, 'random_len'>): Uint8Array {
  return crypto.getRandomValues(new Uint8Array(core.random_len()));
}
