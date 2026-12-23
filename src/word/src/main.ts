// The `word` engine of the Office process: questions on the standard input, answers on the standard output.

import { Engine } from './engine.ts';
import { frame, messages } from './frames.ts';

// The standard output is for answers alone, and the document library writes notes there.
console.log = console.info = console.debug = console.error;

const engine = new Engine();
for await (const question of messages(Bun.stdin.stream())) {
  await Bun.write(Bun.stdout, frame(await engine.answer(question)));
}
