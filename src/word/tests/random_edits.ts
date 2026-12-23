// Edits documents at random, saves them and counts what came out: `bun tests/random_edits.ts <seconds> <file.docx>...`.
// For a new version of the engine, on a folder of real documents; it is no part of `bun test`.

import type { YrsSession } from '@betteroffice/docx/yrs';

import { open, save } from '../src/word.ts';
import { person } from './documents.ts';

type Edit = (
  session: YrsSession,
  story: string,
  paraId: string,
  length: number,
  next?: string,
) => unknown;

let seed = 7;
const random = (below: number) => {
  seed = (seed * 1103515245 + 12345) & 0x7fffffff;
  return (seed >> 8) % below;
};
const range = (story: string, paraId: string, from: number, to: number, last = paraId) => ({
  story,
  start: { paraId, offset: from },
  end: { paraId: last, offset: to },
});
const half = (length: number) => Math.max(1, length >> 1);

const EDITS: Record<string, Edit> = {
  type: (session, story, paraId, length) =>
    session.insertText({ story, paraId, offset: random(length + 1) }, 'typed '),
  split: (session, story, paraId, length) =>
    session.splitParagraph({ story, paraId, offset: random(length + 1) }),
  merge: (session, story, paraId) => session.mergeParagraphs(story, paraId),
  delete: (session, story, paraId, length) =>
    session.deleteRange(range(story, paraId, random(half(length)), length)),
  deleteAcross: (session, story, paraId, length, next) =>
    next && session.deleteRange(range(story, paraId, length, 1, next)),
  bold: (session, story, paraId, length) =>
    session.toggleMark(range(story, paraId, 0, half(length)), { type: 'bold' }),
  align: (session, story, paraId) =>
    session.setParagraphAttrs(range(story, paraId, 0, 0), { alignment: 'center' }),
  heading: (session, story, paraId) =>
    session.applyParagraphStyle(range(story, paraId, 0, 0), 'Heading1'),
  link: (session, story, paraId, length) =>
    session.setHyperlink(range(story, paraId, 0, half(length)), { href: 'https://example.com/' }),
  bullet: (session, story, paraId) =>
    session.setParagraphAttrs(
      range(story, paraId, 0, 0),
      session.ensureListDefinition(story, paraId, 'bullet'),
    ),
};

const reason = (error: unknown) => (error instanceof Error ? error.message : String(error));

async function run(path: string, seconds: number): Promise<void> {
  const file = await Bun.file(path).bytes();
  const counts = new Map<string, number>();
  const end = Date.now() + seconds * 1000;
  const state = await open(file);
  for (let round = 0; Date.now() < end; round++) {
    const session = await person(file, state);
    const done: string[] = [];
    // One edit alone, then many together.
    for (let left = round % 4 === 3 ? 12 : 1; left > 0; left--) {
      const stories = session.storyIds().filter((story) => story.startsWith('body'));
      const story = random(3) ? 'body' : stories[random(stories.length)]!;
      const all = session.paragraphs(story);
      const index = random(all.length);
      const name = Object.keys(EDITS)[random(Object.keys(EDITS).length)]!;
      if (!all[index]) continue;
      try {
        EDITS[name]!(
          session,
          story,
          all[index].paraId,
          all[index].text.length,
          all[index + 1]?.paraId,
        );
        done.push(name);
      } catch {
        // The engine takes no such edit here; nor does it from a person.
      }
    }
    const result = await save(file, session.encodeState()).then(() => 'saved', reason);
    session.destroy();
    const line = result === 'saved' ? result : `${done.join(' ')}: ${result}`;
    counts.set(line, (counts.get(line) ?? 0) + 1);
  }
  console.log(path, Object.fromEntries(counts));
}

console.debug = () => {};
const [seconds, ...paths] = process.argv.slice(2);
for (const path of paths)
  await run(path, Number(seconds)).catch((error) => console.log(path, reason(error)));
