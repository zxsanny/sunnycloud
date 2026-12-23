import { describe, expect, it } from 'vitest';
import { encodeText, opensInEditor } from './textFile';

const file = (name: string, media_type: string | null = null) => ({ name, media_type });

describe('which files open in the editor', () => {
  it('takes text extensions in any case, a bare dot name, and the source of a page or a drawing', () => {
    // Arrange
    const files = [
      ...['notes.txt', 'APP.LOG', 'config.yaml', '.env', 'data.csv', 'main.py', 'run.cmd'],
      ...['note.xml', 'app.js', 'drawing.svg'],
    ].map((name) => file(name));

    // Act
    const opened = [...files, file('page.html', 'text/html')].map(opensInEditor);

    // Assert
    expect(opened).toEqual(opened.map(() => true));
  });

  it('leaves images, videos, other types and names without an extension alone', () => {
    // Arrange
    const files = [
      file('photo.txt', 'image/jpeg'),
      file('clip.ts', 'video/mp4'),
      file('report.pdf', 'application/pdf'),
      file('polyglot.gif', 'text/html'),
      file('archive.zip'),
      file('README'),
      file('txt'),
    ];

    // Act
    const opened = files.map((one) => opensInEditor(one));

    // Assert
    expect(opened).toEqual(files.map(() => false));
  });
});

it('writes a text with the line ends and the byte-order mark of its file', async () => {
  // Act
  const written = await Promise.all(
    [
      { text: 'один\ntwo\n', crlf: true, bom: true },
      { text: 'one\ntwo', crlf: false, bom: false },
    ].map(async (document) => [...new Uint8Array(await encodeText(document).arrayBuffer())]),
  );

  // Assert
  expect(written).toEqual(
    ['\uFEFFодин\r\ntwo\r\n', 'one\ntwo'].map((text) => [...new TextEncoder().encode(text)]),
  );
});
