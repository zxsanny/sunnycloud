import { expect, test } from 'bun:test';
import { unzipSync, zipSync } from 'fflate';

import { open, Refused, save, Unreadable } from '../src/word.ts';
import { at, document, markup, person, text, type } from './documents.ts';

/** An element of a namespace the engine does not know makes it write the whole part anew. */
const FOREIGN = ['<x:mark xmlns:x="urn:other"/>', 'xmlns:x="urn:other"'] as const;
const BREAK = '<w:p><w:r><w:br w:type="page"/></w:r></w:p>';

const drawing = (name: string, crop = '') =>
  `<w:drawing><wp:inline distT="1" distB="2" distL="3" distR="4"><wp:extent cx="952500" cy="952500"/><wp:effectExtent l="5" t="6" r="7" b="8"/><wp:docPr id="1" name="Our dot" descr="${name}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="9" name="dot.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId7" cstate="print"/><a:srcRect${crop}/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr bwMode="auto"><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="952500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>`;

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
  const other =
    '<w:p><w:r><w:rPr><w:noProof/><w:w w:val="90"/></w:rPr><w:t>Kept</w:t></w:r><w:r><w:t xml:space="preserve"> whole</w:t></w:r></w:p>';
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
  for (const detail of [
    '<w:tblCaption w:val="Prices"/>',
    '<w:vMerge/><w:vAlign w:val="bottom"/>',
  ]) {
    expect(saved).toContain(detail);
  }
});

test('a page break stays where the people see it', async () => {
  const file = document(text('Before') + BREAK + text('After'));
  const state = await open(file);
  const edits = {
    'typing in its paragraph': (session: Awaited<ReturnType<typeof person>>) =>
      type(session, 1, 0, 'Typed'),
    'a new line before it': (session) =>
      session.splitParagraph({ story: 'body', paraId: at(session, 1), offset: 0 }),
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
  const picture = drawing('A dot');
  const file = document(`<w:p><w:r><w:t>A dot: </w:t></w:r><w:r>${picture}</w:r></w:p>`);
  const anna = await person(file);
  anna.splitParagraph({ story: 'body', paraId: at(anna, 0), offset: 2 });
  type(anna, 1, 0, 'big ');

  const saved = markup(await save(file, anna.encodeState()));

  expect(saved).toContain('big ');
  expect(saved).toContain(picture);
});

test('a picture is not taken for another one of the same file and size', async () => {
  const dog = drawing('Dog', ' r="50000"');
  const line = (picture: string) => `<w:p><w:r><w:t>See </w:t></w:r><w:r>${picture}</w:r></w:p>`;
  const file = document(line(drawing('Cat', ' l="50000"')) + line(dog));
  const anna = await person(file);
  const paraId = at(anna, 0);
  anna.deleteRange({ story: 'body', start: { paraId, offset: 4 }, end: { paraId, offset: 5 } });
  type(anna, 1, 0, 'Now ');

  const saved = markup(await save(file, anna.encodeState()));

  expect(saved).toContain(dog);
  expect(saved).not.toContain('Cat');
});

test('a change of a picture is saved, not undone', async () => {
  const file = document(`<w:p><w:r><w:t>See </w:t></w:r><w:r>${drawing('Dog')}</w:r></w:p>`);
  const anna = await person(file);
  const place = { story: 'body', paraId: at(anna, 0), offset: 4 };
  anna.setImageGeometryAt(place, {
    widthEmu: 952500,
    heightEmu: 952500,
    other: { wrapType: 'topAndBottom' },
  });

  expect(markup(await save(file, anna.encodeState()))).toContain('<wp:wrapTopAndBottom/>');
});

test('a new picture and a tracked insertion are saved', async () => {
  const file = document(text('First') + text('Second'));
  const anna = await person(file);
  const src =
    'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==';
  anna.insertImage(
    { story: 'body', paraId: at(anna, 0), offset: 5 },
    { src, width: 50, height: 50, wrapType: 'inline' },
  );
  const suggestion = { name: 'Anna', date: '2026-12-01T10:00:00Z' };
  anna.insertText({ story: 'body', paraId: at(anna, 1), offset: 6 }, ' of all', suggestion);

  const saved = markup(await save(file, anna.encodeState()));

  expect(saved).toContain('<w:drawing>');
  expect(saved).toMatch(/<w:ins [^>]*w:author="Anna"[^>]*><w:r><w:t[^>]*> of all</);
});

test('the settings of an edited paragraph stay, also those the engine does not know', async () => {
  const settings = '<w:pPr><w:keepNext/><w:mirrorIndents/><w:textAlignment w:val="top"/></w:pPr>';
  const odd = `<w:p><w:r><w:t>Odd</w:t></w:r>${FOREIGN[0]}</w:p>`;
  const file = document(`<w:p>${settings}<w:r><w:t>Edited</w:t></w:r></w:p>${odd}`, FOREIGN[1]);
  const state = await open(file);
  const [anna, boris] = [await person(file, state), await person(file, state)];
  type(anna, 0, 0, 'Now ');
  const paraId = at(boris, 0);
  boris.setParagraphAttrs(
    { story: 'body', start: { paraId, offset: 0 }, end: { paraId, offset: 0 } },
    { alignment: 'center' },
  );

  expect(markup(await save(file, anna.encodeState()))).toContain(settings);
  const centred = markup(await save(file, boris.encodeState()));
  for (const setting of [
    '<w:mirrorIndents/><w:jc w:val="center"/>',
    '<w:textAlignment w:val="top"/>',
  ]) {
    expect(centred).toContain(setting);
  }
});

test('what nobody sees goes only with the text around it', async () => {
  // The engine drops this tab when its paragraph is edited.
  const file = document(
    text('First') +
      '<w:p><w:r><w:t>Left</w:t></w:r><w:r><w:ptab w:relativeTo="margin" w:alignment="right" w:leader="none"/></w:r><w:r><w:t>Right</w:t></w:r></w:p>',
  );
  const state = await open(file);
  const [anna, boris] = [await person(file, state), await person(file, state)];
  type(anna, 1, 0, 'Now ');
  const paraId = at(boris, 1);
  boris.deleteRange({ story: 'body', start: { paraId, offset: 2 }, end: { paraId, offset: 7 } });

  expect(save(file, anna.encodeState())).rejects.toThrow(Refused);
  expect(markup(await save(file, boris.encodeState()))).toContain('Le');
});

test('a change of a table, not only of its text, is refused', async () => {
  const table = `<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1440"/></w:tblGrid><w:tr><w:tc><w:tcPr/>${text('Cell')}</w:tc></w:tr></w:tbl>`;
  const file = document(text('Before') + table + text('After'));
  const anna = await person(file);
  anna.setColumnWidth({ story: 'body', tableIndex: 0, row: 0, column: 0 }, 3000);

  expect(save(file, anna.encodeState())).rejects.toThrow(Refused);
});

test('a table can be deleted', async () => {
  const table = `<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1440"/></w:tblGrid><w:tr><w:tc><w:tcPr/>${text('Gone')}</w:tc></w:tr></w:tbl>`;
  const file = document(text('Before') + table + text('After'));
  const anna = await person(file);
  const [first, last] = [at(anna, 0), at(anna, 1)];
  anna.deleteRange({
    story: 'body',
    start: { paraId: first, offset: 6 },
    end: { paraId: last, offset: 1 },
  });

  const saved = markup(await save(file, anna.encodeState()));

  expect(saved).toContain('Before');
  expect(saved).toContain('After');
  expect(saved).not.toContain('<w:tbl>');
});

test('an edit the file cannot hold is refused', async () => {
  // The engine writes a link over text of a tracked change without its address.
  const tracked =
    '<w:p><w:ins w:id="1" w:author="Anna" w:date="2026-12-01T10:00:00Z"><w:r><w:t>Tracked</w:t></w:r></w:ins></w:p>';
  const file = document(text('Text') + tracked);
  const anna = await person(file);
  const paraId = at(anna, 1);
  const range = { story: 'body', start: { paraId, offset: 0 }, end: { paraId, offset: 7 } };
  anna.setHyperlink(range, { href: 'https://example.com/' });

  expect(save(file, anna.encodeState())).rejects.toThrow(Refused);
});

test('a character no file can hold, and text the engine does not read, are refused', async () => {
  const file = document(text('Text') + `<w:p>${FOREIGN[0]}</w:p>`, FOREIGN[1]);
  const anna = await person(file);
  type(anna, 0, 0, '\u0001');

  expect(save(file, anna.encodeState())).rejects.toThrow(Refused);
  expect(open(document(text('<![CDATA[Hidden]]>')))).rejects.toThrow(Refused);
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
