import { readFileSync } from 'node:fs';
import * as excel from '$excel-wasm/sunnycloud_excel';
import type { RoomWorker } from '../../src/lib/live/room/engine';
import { serve } from '../../src/lib/live/room/serve';

/** The Worker of a room, in the process of the test. */
export function roomEngineHere(): RoomWorker {
  excel.initSync({ module: readFileSync('wasm/excel/sunnycloud_excel_bg.wasm') });
  const answer = serve(excel);
  let ended = false;
  const worker: RoomWorker = {
    onmessage: null,
    onerror: null,
    postMessage(message) {
      void answer(structuredClone(message)).then((data) => {
        if (!ended) worker.onmessage?.({ data });
      });
    },
    terminate: () => (ended = true),
  };
  return worker;
}
