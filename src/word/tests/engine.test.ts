import { expect, test } from 'bun:test';

import { ANSWER, ASK, Engine } from '../src/engine.ts';
import { document, markup, person, text, type } from './documents.ts';

const NOTHING: Uint8Array = new Uint8Array();

async function asked(
  engine: Engine,
  kind: number,
  bytes: Uint8Array = NOTHING,
): Promise<Uint8Array> {
  const answer = await engine.answer({ kind, bytes });
  expect(answer.kind).toBe(ANSWER.DONE);
  return answer.bytes;
}

async function opened(file: Uint8Array): Promise<{ engine: Engine; state: Uint8Array }> {
  const engine = new Engine();
  await asked(engine, ASK.OPEN, file);
  return { engine, state: await asked(engine, ASK.STATE) };
}

/** What a person types, one update for each word. */
async function typed(file: Uint8Array, state: Uint8Array, line: number, words: string[]) {
  const session = await person(file, state);
  const edits: Uint8Array[] = [];
  session.onUpdate((update) => edits.push(update));
  for (const word of words) type(session, line, 0, word);
  return { session, edits };
}

const behindLength = (bytes: Uint8Array) => {
  const length = Buffer.alloc(4);
  length.writeUInt32LE(bytes.length);
  return Buffer.concat([length, bytes]);
};

test('edits of two people, one by one, come to the same document everywhere', async () => {
  const file = document(text('one') + text('two'));
  const { engine, state } = await opened(file);
  const anna = await typed(file, state, 0, ['Anna ', 'Yes ']);
  const boris = await typed(file, state, 1, ['Boris ']);

  const order = [anna.edits[0]!, boris.edits[0]!, anna.edits[1]!];
  for (const edit of order) await asked(engine, ASK.EDIT, edit);
  boris.edits.forEach((edit) => anna.session.applyUpdate(edit));
  const saved = await asked(engine, ASK.SAVE);

  expect(await asked(engine, ASK.STATE)).toEqual(anna.session.encodeState());
  expect(markup(saved)).toMatch(/Yes Anna one.*Boris two/);

  const again = new Engine();
  await asked(again, ASK.OPEN, file);
  await asked(again, ASK.FOLLOW, Buffer.concat([state, ...order].map(behindLength)));
  expect(await asked(again, ASK.SAVE)).toEqual(saved);
});

test('an edit that is none ends the engine', async () => {
  const file = document(text('one'));
  const { state } = await opened(file);
  const { edits } = await typed(file, state, 0, ['first ', 'second ']);

  for (const wrong of [edits[1]!, new Uint8Array([9, 9, 9]), NOTHING]) {
    const { engine } = await opened(file);
    expect(engine.answer({ kind: ASK.EDIT, bytes: wrong })).rejects.toThrow();
  }
});
