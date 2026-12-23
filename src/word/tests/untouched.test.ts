import { expect, test } from 'bun:test';
import { strToU8 } from 'fflate';

import { lostParts, type Edited } from '../src/untouched.ts';

const NOBODY: Edited = {
  paragraphs: new Map(),
  removed: new Map(),
  left: new Map(),
  shortened: new Map(),
};
const TEXT = 'word/document.xml';

const parts = (body: string, more = {}) => ({
  [TEXT]: strToU8(`<w:body>${body}</w:body>`),
  ...more,
});
const paragraph = (words: string, looks = '') =>
  `<w:p><w:r>${looks}<w:t>${words}</w:t></w:r></w:p>`;
const edited = (...ordinals: number[]): Edited => ({
  ...NOBODY,
  paragraphs: new Map([[TEXT, new Set(ordinals)]]),
});

test('a loss is found', () => {
  const [one, two] = [paragraph('One'), paragraph('Two', '<w:rPr><w:noProof/></w:rPr>')];
  const original = parts(one + two, { 'word/media/a.png': strToU8('a') });
  const media = { 'word/media/a.png': strToU8('a') };

  expect(lostParts(original, parts(one + two), edited(0))).toEqual(['word/media/a.png']);
  expect(lostParts(original, parts(one, media), edited(0))).toEqual([TEXT]);
  expect(lostParts(original, parts(one + paragraph('Two'), media), edited(0))).toEqual([TEXT]);
  expect(lostParts(original, parts(two + one, media), edited())).toEqual([TEXT]);
});

test('an edit is no loss, nor is another way to write the same', () => {
  const original = parts(
    paragraph('One') + '<w:p w:rsidR="00A1"><w:pPr></w:pPr><w:proofErr w:type="spellStart"/></w:p>',
  );

  expect(lostParts(original, parts(paragraph('Other') + '\n <w:p/>'), edited(0))).toEqual([]);
});

test('a table goes only with its last paragraph', () => {
  const row = (words: string) => `<w:tr><w:tc>${paragraph(words)}</w:tc></w:tr>`;
  const original = parts(`<w:tbl>${row('One')}${row('Two')}</w:tbl>`);
  const gone = (removed: number[], left: number[]): Edited => ({
    ...NOBODY,
    removed: new Map([[TEXT, new Set(removed)]]),
    left: new Map([[TEXT, new Set(left)]]),
  });

  expect(lostParts(original, parts(''), gone([0, 1], []))).toEqual([]);
  expect(lostParts(original, parts(''), gone([0], [1]))).toEqual([TEXT]);
});
