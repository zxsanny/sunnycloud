import { expect, test } from 'bun:test';
import { unzipSync, zipSync } from 'fflate';

import { open, Refused, save, Unreadable } from '../src/word.ts';
import { at, document, markup, person, text, type } from './documents.ts';

/** An element of a namespace the engine does not know makes it write the whole part anew. */
const FOREIGN = ['<x:mark xmlns:x="urn:other"/>', 'xmlns:x="urn:other"'] as const;
const BREAK = '<w:p><w:r><w:br w:type="page"/></w:r></w:p>';

const breaksIn = (xml: string) => xml.split('<w:br w:type="page"/>').length - 1;

test('the edits of two people are both in the file', async () => {
  const file = document(text('First') + text('Second'));
  const state = await open(file);
  const [anna, boris] = [await person(file, state), await person(file, state)];
  type(anna, 0, 5, ' by Anna');
  type(boris, 1, 6, ' by Boris');

  const [ofAnna, ofBoris] = [anna.encodeState(), boris.encodeState()];
  anna.applyUpdate(ofBoris);
  boris.applyUpdate(ofAnna);
  const saved = await save(file, anna.encodeState());

  expect(markup(saved)).toContain('First by Anna');
  expect(markup(saved)).toContain('Second by Boris');
  expect(await save(file, boris.encodeState())).toEqual(saved);
});

test('what nobody touched stays as it was written', async () => {
  const other = '<w:p><w:r><w:rPr><w:noProof/><w:w w:val="90"/></w:rPr><w:t>Kept</w:t></w:r><w:r><w:t xml:space="preserve"> whole</w:t></w:r></w:p>';
  const file = document(text('Edited') + other);
  const anna = await person(file);
  type(anna, 0, 0, 'Now ');

  const saved = await save(file, anna.encodeState());

  expect(markup(saved)).toContain('Now Edited');
  expect(markup(saved)).toContain(other);
  expect(unzipSync(saved)['customXml/item1.xml']).toEqual(unzipSync(file)['customXml/item1.xml']!);
});

test('what nobody touched stays also where the engine writes everything anew', async () => {
  const cell = (merge: string, words: string) =>
    `<w:tc><w:tcPr><w:tcW w:w="1440" w:type="dxa"/>${merge}</w:tcPr>${words ? text(words) : '<w:p/>'}</w:tc>`;
  const table =
    '<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblCaption w:val="Prices"/></w:tblPr><w:tblGrid><w:gridCol w:w="1440"/><w:gridCol w:w="1440"/></w:tblGrid>' +
    `<w:tr>${cell('<w:vMerge w:val="restart"/>', 'Tall')}${cell('', 'One')}</w:tr>` +
    `<w:tr>${cell('<w:vMerge/><w:vAlign w:val="bottom"/>', '')}${cell('', 'Two')}</w:tr></w:tbl>`;
  const odd = `<w:p><w:r><w:rPr><w:noProof/></w:rPr><w:t>Odd</w:t></w:r>${FOREIGN[0]}</w:p>`;
  const file = document(text('Edited') + table + odd, FOREIGN[1]);
  const anna = await person(file);
  type(anna, 0, 0, 'Now ');

  const saved = markup(await save(file, anna.encodeState()));

  expect(saved).toContain('Now Edited');
  expect(saved).toContain(odd);
  for (const detail of ['<w:tblCaption w:val="Prices"/>', '<w:vMerge/><w:vAlign w:val="bottom"/>']) {
    expect(saved).toContain(detail);
  }
});

test('a page break stays where the people see it', async () => {
  const file = document(text('Before') + BREAK + text('After'));
  const state = await open(file);
  const edits = {
    'typing in its paragraph': (session: Awaited<ReturnType<typeof person>>) => type(session, 1, 0, 'Typed'),
    'a new line before it': (session) => session.splitParagraph({ story: 'body', paraId: at(session, 1), offset: 0 }),
    'typing after it': (session) => type(session, 2, 0, 'Typed '),
    'deleting the line it is on': (session) => session.mergeParagraphs('body', at(session, 1)),
  } satisfies Record<string, (session: Awaited<ReturnType<typeof person>>) => unknown>;

  for (const [what, edit] of Object.entries(edits)) {
    const anna = await person(file, state);
    edit(anna);
    const saved = markup(await save(file, anna.encodeState()));

    expect(breaksIn(saved), what).toBe(1);
    expect(saved.indexOf('Before'), what).toBeLessThan(saved.indexOf('<w:br w:type="page"/>'));
    expect(saved.indexOf('<w:br w:type="page"/>'), what).toBeLessThan(saved.indexOf('After'));
  }
});

test('a picture keeps all it says when the text beside it is edited', async () => {
  const picture =
    '<w:drawing><wp:inline distT="1" distB="2" distL="3" distR="4"><wp:extent cx="952500" cy="952500"/><wp:effectExtent l="5" t="6" r="7" b="8"/><wp:docPr id="1" name="Our dot" descr="A dot"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="9" name="dot.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId7" cstate="print"/><a:srcRect/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr bwMode="auto"><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="952500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>';
  const file = document(`<w:p><w:r><w:t>A dot: </w:t></w:r><w:r>${picture}</w:r></w:p>`);
  const anna = await person(file);
  anna.splitParagraph({ story: 'body', paraId: at(anna, 0), offset: 2 });
  type(anna, 1, 0, 'big ');

  const saved = markup(await save(file, anna.encodeState()));

  expect(saved).toContain('big ');
  expect(saved).toContain(picture);
});

test('a table can be deleted', async () => {
  const table = `<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1440"/></w:tblGrid><w:tr><w:tc><w:tcPr/>${text('Gone')}</w:tc></w:tr></w:tbl>`;
  const file = document(text('Before') + table + text('After'));
  const anna = await person(file);
  const [first, last] = [at(anna, 0), at(anna, 1)];
  anna.deleteRange({ story: 'body', start: { paraId: first, offset: 6 }, end: { paraId: last, offset: 1 } });

  const saved = markup(await save(file, anna.encodeState()));

  expect(saved).toContain('Before');
  expect(saved).toContain('After');
  expect(saved).not.toContain('<w:tbl>');
});

test('an edit the file cannot hold is refused', async () => {
  // The engine writes a link over text of a tracked change without its address.
  const tracked = '<w:p><w:ins w:id="1" w:author="Anna" w:date="2026-12-01T10:00:00Z"><w:r><w:t>Tracked</w:t></w:r></w:ins></w:p>';
  const file = document(text('Text') + tracked);
  const anna = await person(file);
  const paraId = at(anna, 1);
  const range = { story: 'body', start: { paraId, offset: 0 }, end: { paraId, offset: 7 } };
  anna.setHyperlink(range, { href: 'https://example.com/' });

  expect(save(file, anna.encodeState())).rejects.toThrow(Refused);
});

test('what is no document, or unpacks to too much, is not opened', async () => {
  const large = Buffer.from(document(text('Text')));
  // The size a part has when it is unpacked, in the list at the end of the package.
  const entry = large.indexOf(Buffer.from([0x50, 0x4b, 0x01, 0x02]));
  large.writeUInt32LE(300 << 20, entry + 24);

  expect(open(new Uint8Array(large))).rejects.toThrow(Unreadable);
  expect(open(new TextEncoder().encode('no package'))).rejects.toThrow(Unreadable);
  expect(open(zipSync({ 'a.txt': new Uint8Array(3) }))).rejects.toThrow(Unreadable);
});
