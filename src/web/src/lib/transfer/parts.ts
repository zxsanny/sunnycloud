// What a Worker of another module builds on. The barrel is for pages: it makes the transfer service and its Worker.
export { DownloadEngine, type Sink } from './download';
export type { ContentSource, DownloadFailure, DownloadSink, FromWorker } from './protocol';
export { openSink } from './sinks';
export type { WasmApi } from './wasm';
