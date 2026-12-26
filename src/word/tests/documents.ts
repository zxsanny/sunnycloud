// Small Word documents for the tests, and what a person does to one.

import { createYrsSession, type YrsSession } from '@betteroffice/docx/yrs';
import { strFromU8, strToU8, unzipSync, zipSync } from 'fflate';

import { open } from '../src/word.ts';

const PACKAGE = 'http://schemas.openxmlformats.org/package/2006';
const OFFICE = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const XML = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';
const NAMESPACES = [
  'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"',
  `xmlns:r="${OFFICE}"`,
  'xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"',
  'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"',
  'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"',
].join(' ');
const PIXEL = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
  'base64',
);

/** A document with this markup as its text. `root` goes to the first tag of the part. */
export function document(body: string, root = ''): Uint8Array {
  const parts = {
    '[Content_Types].xml': `${XML}<Types xmlns="${PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>`,
    '_rels/.rels': `${XML}<Relationships xmlns="${PACKAGE}/relationships"><Relationship Id="rId1" Type="${OFFICE}/officeDocument" Target="word/document.xml"/></Relationships>`,
    'word/_rels/document.xml.rels': `${XML}<Relationships xmlns="${PACKAGE}/relationships"><Relationship Id="rId7" Type="${OFFICE}/image" Target="media/dot.png"/></Relationships>`,
    'word/document.xml': `${XML}<w:document ${NAMESPACES} ${root}><w:body>${body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>`,
    'customXml/item1.xml': `${XML}<unknown>to the editor</unknown>`,
  };
  const files = Object.entries(parts).map(([name, text]) => [name, strToU8(text)]);
  return zipSync({ ...Object.fromEntries(files), 'word/media/dot.png': new Uint8Array(PIXEL) });
}

export const text = (words: string) => `<w:p><w:r><w:t>${words}</w:t></w:r></w:p>`;

export const markup = (file: Uint8Array) => strFromU8(unzipSync(file)['word/document.xml']!);

/** The document as one person has it, who came in when nobody had edited it. */
export async function person(file: Uint8Array, state?: Uint8Array): Promise<YrsSession> {
  const session = await createYrsSession({ clientId: 1000 + Math.floor(Math.random() * 1e6) });
  session.openDocx(file, false);
  session.loadState(state ?? (await open(file)));
  return session;
}

/** The id of the paragraph with this number in the text. */
export const at = (session: YrsSession, index: number) => session.paragraphs('body')[index]!.paraId;

export function type(session: YrsSession, index: number, offset: number, words: string): void {
  session.insertText({ story: 'body', paraId: at(session, index), offset }, words);
}
