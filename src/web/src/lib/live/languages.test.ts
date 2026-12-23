import { language } from '@codemirror/language';
import { EditorState } from '@codemirror/state';
import { highlightCode, classHighlighter } from '@lezer/highlight';
import { describe, expect, it } from 'vitest';
import { languageOf } from './languages';

/** What the colours tell apart: each coloured piece with its kind. */
async function coloured(name: string, text: string) {
  const extension = await languageOf(name);
  if (!extension) return null;
  const parser = EditorState.create({ extensions: extension }).facet(language)?.parser;
  const pieces: string[] = [];
  if (parser) {
    highlightCode(
      text,
      parser.parse(text),
      classHighlighter,
      (piece, kind) => {
        if (kind) pieces.push(`${piece}=${kind.split(' ')[0]?.replace('tok-', '')}`);
      },
      () => undefined,
    );
  }
  return pieces;
}

describe('the colours of a file', () => {
  it.each([
    ['app.js', 'const a = "x"', 'const=keyword'],
    ['app.ts', 'interface A {}', 'interface=keyword'],
    ['page.HTML', '<p>x</p>', 'p=typeName'],
    ['main.css', 'a { color: red }', 'color=propertyName'],
    ['drawing.svg', '<svg/>', 'svg=typeName'],
    ['note.xml', '<a/>', 'a=typeName'],
    ['main.py', 'def f(): pass', 'def=keyword'],
    ['run.sh', 'if true; then echo; fi', 'if=keyword'],
    ['run.ps1', 'function A {}', 'function=keyword'],
    ['data.json', '{"a": true}', 'true=bool'],
    ['data.yaml', '# note', '# note=comment'],
    ['query.sql', 'select 1', 'select=keyword'],
    ['README.md', '# Title', ' Title=heading'],
  ])('knows %s', async (name, text, expected) => {
    // Act
    const pieces = await coloured(name, text);

    // Assert
    expect(pieces).toContain(expected);
  });

  it('tells the parts of a Windows command file apart', async () => {
    // Arrange
    const script = ['@echo off', 'REM note', ':start', 'if "%1"=="" goto start & rem end'].join(
      '\n',
    );

    // Act
    const pieces = await coloured('build.cmd', script);

    // Assert
    expect(pieces).toEqual([
      '@=meta',
      'echo=keyword',
      'off=keyword',
      'REM note=comment',
      ':start=labelName',
      'if=keyword',
      '"%1"=string',
      '===operator',
      '""=string',
      'goto=keyword',
      'start=keyword',
      '&=operator',
      'rem end=comment',
    ]);
  });

  it('leaves plain text and unknown names without colours', async () => {
    // Act
    const extensions = await Promise.all(['notes.txt', 'app.log', 'README'].map(languageOf));

    // Assert
    expect(extensions).toEqual([null, null, null]);
  });
});
