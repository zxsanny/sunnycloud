import * as excel from '$excel-wasm/sunnycloud_excel';
import wasmUrl from '$excel-wasm/sunnycloud_excel_bg.wasm?url';
import type { FromWorker, ToWorker } from './protocol';
import { serve } from './serve';

const post = (message: FromWorker) => self.postMessage(message);
const loaded = excel.default({ module_or_path: wasmUrl }).then(() => serve(excel));

// From the first moment: a message that comes with nobody listening is lost, also while the engine loads.
self.onmessage = ({ data }: MessageEvent<ToWorker>) => {
  loaded.then(
    (answer) => post(answer(data)),
    (cause: unknown) => post({ id: data.id, error: String(cause), broken: true }),
  );
};
