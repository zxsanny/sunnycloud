import type { Document } from '@betteroffice/docx/types/document';
import { createYrsSession, type YrsSession } from '@betteroffice/docx/yrs';
import { expect, test } from 'vitest';
import { blankDocx } from '../../../pages/files/blankOffice';
import { save } from '$word-file';
import { Edits } from './edits';

/** A person with a new document. `saved` makes the file the way the server does, which refuses an edit it would lose. */
async function person(state?: Uint8Array) {
  const file = new Uint8Array(await (await blankDocx()).arrayBuffer());
  const session = await createYrsSession();
  session.openDocx(file, state === undefined);
  const model = session.materializeDocx() as Document;
  if (state) session.loadState(state);
  session.beginUndoCapture();
  const edits = new Edits(session, model);
  select(session, edits, 0, 0);
  const saved = async () => {
    const again = await createYrsSession();
    again.openDocx(await save(file, session.encodeState()), true);
    return texts(again);
  };
  return { session, edits, saved };
}

const texts = (session: YrsSession) => session.paragraphs('body').map(({ text }) => text);

function select(session: YrsSession, edits: Edits, paragraph: number, from: number, to = from) {
  const paraId = session.paragraphSpans('body')[paragraph]?.paraId ?? '';
  const place = { story: 'body', paraId };
  edits.select({ ...place, offset: from }, { ...place, offset: to });
}

test('pasted lines become paragraphs, and Backspace joins them again', async () => {
  // Arrange
  const { session, edits, saved } = await person();

  // Act
  edits.insert('one\ntwo\nthree');
  select(session, edits, 1, 0);
  edits.remove(-1, 'character');

  // Assert
  expect(await saved()).toEqual(['onetwo', 'three']);
});

test('typing over a selection of several paragraphs replaces it', async () => {
  // Arrange
  const { edits, saved } = await person();
  edits.insert('one\ntwo\nthree');

  // Act
  edits.selectAll();
  edits.insert('new');

  // Assert
  expect(await saved()).toEqual(['new']);
});

test('bold at the cursor counts for what is typed next, and for nothing else', async () => {
  // Arrange
  const { session, edits, saved } = await person();
  edits.insert('plain ');

  // Act
  edits.toggle('bold');
  edits.insert('bold');

  // Assert
  expect(edits.shape()?.marks.bold).toBe(true);
  select(session, edits, 0, 0, 5);
  expect(edits.shape()?.marks.bold).toBe(false);
  expect(await saved()).toEqual(['plain bold']);
});

test('after a heading comes a normal paragraph', async () => {
  // Arrange
  const { edits, saved } = await person();
  edits.insert('Title');
  edits.setStyle('Heading1');

  // Act
  edits.newParagraph();
  edits.insert('text');

  // Assert
  expect(edits.shape()?.style).toBe('Normal');
  expect(await saved()).toEqual(['Title', 'text']);
});

test('Backspace at the start of a list item takes the bullet and then joins', async () => {
  // Arrange
  const { session, edits, saved } = await person();
  edits.insert('one\ntwo');
  edits.selectAll();
  edits.toggleList('bullet');
  expect(edits.shape()?.list).toBe('bullet');
  select(session, edits, 1, 0);

  // Act
  edits.remove(-1, 'character');
  const between = [edits.shape()?.list, texts(session)];
  edits.remove(-1, 'character');

  // Assert
  expect(between).toEqual([null, ['one', 'two']]);
  expect(await saved()).toEqual(['onetwo']);
});

test('a link is changed and taken away with the cursor in it, and needs words', async () => {
  // Arrange
  const { session, edits, saved } = await person();
  edits.insert('see here now');
  expect(edits.link('https://a.test')).toBe('LinkNeedsText');
  select(session, edits, 0, 4, 8);

  // Act
  edits.link('https://a.test');
  select(session, edits, 0, 6);
  edits.link('https://b.test');
  const changed = edits.shape()?.link;
  await saved();
  edits.link(null);

  // Assert
  expect(changed).toBe('https://b.test');
  expect(edits.shape()?.link).toBeNull();
  expect(await saved()).toEqual(['see here now']);
});

test('undo takes back the own edits only', async () => {
  // Arrange
  const mine = await person();
  const theirs = await person(mine.session.encodeState());
  mine.session.onUpdate(
    (update, origin) => origin === 'local' && theirs.session.applyUpdate(update),
  );
  theirs.session.onUpdate(
    (update, origin) => origin === 'local' && mine.session.applyUpdate(update),
  );
  mine.edits.insert('mine');
  theirs.edits.insert('theirs ');

  // Act
  mine.edits.undo();

  // Assert
  expect(texts(mine.session)).toEqual(['theirs ']);
  expect(await theirs.saved()).toEqual(['theirs ']);
});
