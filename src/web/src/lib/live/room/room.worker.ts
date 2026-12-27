import * as excel from '$excel-wasm/sunnycloud_excel';
import wasmUrl from '$excel-wasm/sunnycloud_excel_bg.wasm?url';
import type { FromWorker, ToWorker } from './protocol';
import { serve } from './serve';

const answer = excel.default({ module_or_path: wasmUrl }).then(() => serve(excel));

self.onmessage = ({ data }: MessageEvent<ToWorker>) => {
  void answer
    .then(
      (ask) => ask(data),
      (cause: unknown): FromWorker => ({ id: data.id, refused: String(cause), broken: true }),
    )
    .then((said) => self.postMessage(said));
};
