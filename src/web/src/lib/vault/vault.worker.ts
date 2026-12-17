import * as wasm from '$wasm/sync_core_wasm';
import wasmUrl from '$wasm/sync_core_wasm_bg.wasm?url';
import * as core from '$vault-wasm/vault_core';
import coreUrl from '$vault-wasm/vault_core_bg.wasm?url';
import { createApi } from '$lib/api';
import { openSink } from '$lib/transfer/parts';
import { VaultEngine } from './engine';
import type { FromVault, Request } from './protocol';

// The module Worker of the vault page: the only place where a key exists. Ending it is what makes the vault locked,
// because the memory of a WASM module cannot be guaranteed to be wiped.
const post = (message: FromVault) => self.postMessage(message);

try {
  await Promise.all([
    wasm.default({ module_or_path: wasmUrl }),
    core.default({ module_or_path: coreUrl }),
  ]);
  const engine = new VaultEngine({ core, wasm, api: createApi(), post, openSink });
  self.onmessage = (event: MessageEvent<Request>) => void engine.handle(event.data);
  post({ type: 'ready' });
} catch (cause) {
  console.error('The vault Worker could not load its modules.', cause);
  post({ type: 'fatal' });
}
