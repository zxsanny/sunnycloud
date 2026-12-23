// The engine as the image has it: one script, and the compiled parts of the document library where it looks for them.

import { cp, rm } from 'node:fs/promises';

const LIBRARY = 'node_modules/@betteroffice/docx/dist';

await rm('dist', { recursive: true, force: true });
const { success, logs } = await Bun.build({
  entrypoints: ['src/main.ts'],
  outdir: 'dist',
  target: 'bun',
});
if (!success) throw new AggregateError(logs, 'the engine was not bundled');
for (const part of ['edit/docx_edit', 'opc/ooxml_opc', 'parse/docx_parse']) {
  await cp(`${LIBRARY}/generated/${part}_bg.wasm`, `dist/generated/${part}_bg.wasm`);
}
