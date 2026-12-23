import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { NodeView } from '$lib/api';
import { makeNode } from '../../../tests/support/treeServer';
import { NEW_FILES, fileName, startName } from './newItem';

// Follows the document as Word and Excel do: the package link, the type of each part, the part's own links. Python's
// zipfile and XML parser share no code with the writer.
const READER = `
import json, posixpath, sys, zipfile
import xml.etree.ElementTree as X
z = zipfile.ZipFile(sys.argv[1])
assert z.testzip() is None
xml = {n: X.fromstring(z.read(n)) for n in z.namelist()}
types = {e.get('PartName'): e.get('ContentType') for e in xml['[Content_Types].xml'] if e.get('PartName')}
def links(rels, base):
    return [posixpath.join(base, e.get('Target')) for e in xml[rels]]
main, = links('_rels/.rels', '')
folder, name = posixpath.split(main)
below = links(f'{folder}/_rels/{name}.rels', folder)
print(json.dumps([[p, types['/' + p].split('.')[-1], xml[p].tag.split('}')[1]] for p in [main, *below]]))
`;

async function parts(kind: 'docx' | 'xlsx'): Promise<unknown> {
  const folder = mkdtempSync(join(tmpdir(), 'sc-office-'));
  try {
    const path = join(folder, 'blank');
    writeFileSync(path, new Uint8Array(await (await NEW_FILES[kind].blank()).arrayBuffer()));
    return JSON.parse(execFileSync('python3', ['-I', '-c', READER, path]).toString());
  } finally {
    rmSync(folder, { recursive: true });
  }
}

describe('new blank documents (AZ-4762)', () => {
  it('has every part of a Word document, each with its type', async () => {
    // Act
    const found = await parts('docx');

    // Assert
    expect(found).toEqual([
      ['word/document.xml', 'main+xml', 'document'],
      ['word/styles.xml', 'styles+xml', 'styles'],
    ]);
  });

  it('has every part of an Excel workbook, each with its type', async () => {
    // Act
    const found = await parts('xlsx');

    // Assert
    expect(found).toEqual([
      ['xl/workbook.xml', 'main+xml', 'workbook'],
      ['xl/worksheets/sheet1.xml', 'worksheet+xml', 'worksheet'],
    ]);
  });

  it('starts with a name that the folder does not have', () => {
    // Arrange
    const items = ['new text document.TXT', 'New Text Document (2).txt'].map((name) =>
      makeNode({ name, kind: 'file' }),
    ) as NodeView[];

    // Act
    const name = startName(NEW_FILES.text, items);

    // Assert
    expect(name).toBe('New Text Document (3).txt');
  });

  it.each([
    ['Letter', '.docx', 'Letter.docx'],
    ['Letter.DOCX', '.docx', 'Letter.DOCX'],
    ['v1.2', '.xlsx', 'v1.2.xlsx'],
    ['todo', '.txt', 'todo.txt'],
    ['readme.md', '.txt', 'readme.md'],
  ])('gives %s with %s the name %s', (typed, extension, expected) => {
    // Act
    const name = fileName(typed, extension);

    // Assert
    expect(name).toBe(expected);
  });
});
