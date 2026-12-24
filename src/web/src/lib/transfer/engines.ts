import { linkApi, type Api } from '$lib/api';
import { DownloadEngine, type RewritableSink } from './download';
import { UploadEngine } from './engine';
import type { DownloadSink, FromWorker, ToWorker } from './protocol';
import type { WasmApi } from './wasm';
import { ZipEngine } from './zipEngine';

export interface EngineDeps {
  wasm: WasmApi;
  api: Api;
  post: (message: FromWorker) => void;
  openSink: (spec: DownloadSink) => Promise<RewritableSink>;
  sleep?: (ms: number) => Promise<void>;
}

/** Takes the page's messages to the engine each is for: the Worker without its shell. */
export function engines(deps: EngineDeps): (message: ToWorker) => void {
  let uploads = new UploadEngine(deps);
  const downloads = new DownloadEngine(deps);
  const zips = new ZipEngine(deps);
  return (message) => {
    if (message.type === 'link')
      uploads = new UploadEngine({ ...deps, api: linkApi(deps.api, message.token) });
    else if (message.type === 'download') void downloads.handle(message);
    else if (message.type === 'zip') void zips.handle(message);
    else if (
      message.type !== 'cancel' ||
      !(downloads.cancel(message.job) || zips.cancel(message.job))
    )
      void uploads.handle(message);
  };
}
