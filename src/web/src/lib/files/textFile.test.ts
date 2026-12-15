import { describe, expect, it } from 'vitest';
import { decodeText, encodeText, opensInEditor } from './textFile';

const file = (name: string, media_type: string | null = null) => ({ name, media_type });

async function bytesOf(blob: Blob): Promise<number[]> {
  return [...new Uint8Array(await blob.arrayBuffer())];
}

describe('which files open in the editor', () => {
  it('takes text extensions in any case and a bare dot name', () => {
    // Arrange
    const names = ['notes.txt', 'APP.LOG', 'config.yaml', '.env', 'data.csv', 'main.py'];

    // Act
    const opened = names.map((name) => opensInEditor(file(name)));

    // Assert
    expect(opened).toEqual(names.map(() => true));
  });

  it('leaves images, videos, active content, other types and names without an extension alone', () => {
    // Arrange
    const files = [
      file('photo.txt', 'image/jpeg'),
      file('clip.ts', 'video/mp4'),
      file('report.pdf', 'application/pdf'),
      file('page.html', 'text/html'),
      file('note.xml'),
      file('app.js'),
      file('drawing.svg'),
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

describe('reading and writing a text', () => {
  it('writes an unchanged CRLF file with a byte-order mark back byte for byte', async () => {
    // Arrange
    const original = new TextEncoder().encode('\uFEFFодин\r\ntwo\r\n');

    // Act
    const document = decodeText(original);
    const written = document && (await bytesOf(encodeText(document)));

    // Assert
    expect(document).toEqual({ text: 'один\ntwo\n', crlf: true, bom: true });
    expect(written).toEqual([...original]);
  });

  it('keeps LF endings and adds no mark', async () => {
    // Arrange
    const original = new TextEncoder().encode('one\ntwo');

    // Act
    const document = decodeText(original);
    const written = document && (await bytesOf(encodeText(document)));

    // Assert
    expect(written).toEqual([...original]);
  });

  it('refuses bytes that are not UTF-8 text', () => {
    // Arrange
    const latin1 = new Uint8Array([0x63, 0x61, 0x66, 0xe9]);
    const binary = new Uint8Array([0x61, 0x00, 0x62]);

    // Act
    const documents = [decodeText(latin1), decodeText(binary)];

    // Assert
    expect(documents).toEqual([null, null]);
  });
});
