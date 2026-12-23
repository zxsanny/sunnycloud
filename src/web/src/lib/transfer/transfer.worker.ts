import * as wasm from '$wasm/sync_core_wasm';
import wasmUrl from '$wasm/sync_core_wasm_bg.wasm?url';
import { createApi } from '$lib/api';
import { engines } from './engines';
import type { FromWorker, ToWorker } from './protocol';
import { openSink } from './sinks';

// The module Worker: loads sync-core-wasm (the .wasm is a separate content-hashed file under the page's own
// origin, instantiated with 'wasm-unsafe-eval'), then runs the engine for every message from the page.
const post = (message: FromWorker) => self.postMessage(message);

try {
  await wasm.default({ module_or_path: wasmUrl });
  const handle = engines({ wasm, api: createApi(), post, openSink });
  self.onmessage = (event: MessageEvent<ToWorker>) => handle(event.data);
  post({ type: 'ready' });
} catch (cause) {
  console.error('The transfer worker could not load sync-core-wasm.', cause);
  post({ type: 'fatal', message: cause instanceof Error ? cause.message : 'wasm load failed' });
}
