import { describe, expect, it } from 'vitest';
import { readDropped, type DropEntry } from './dropTree';

function fileEntry(fullPath: string): DropEntry {
  const file = new File(['x'], fullPath.split('/').pop() ?? fullPath);
  return { isDirectory: false, fullPath, file: (done) => done(file) };
}

/** A folder whose reader answers in pieces of `piece` entries, then with none (Chromium: 100 at a time). */
function dirEntry(fullPath: string, children: DropEntry[], piece = 100): DropEntry {
  return {
    isDirectory: true,
    fullPath,
    createReader: () => {
      let at = 0;
      return {
        readEntries: (done) => {
          done(children.slice(at, at + piece));
          at += piece;
        },
      };
    },
  };
}

describe('reading a drop', () => {
  it('reads every piece of a large folder, keeps the paths and lists only the empty folders', async () => {
    // Arrange
    const many = Array.from({ length: 250 }, (_, i) => fileEntry(`/Big/f-${i}.txt`));
    const drop = {
      files: [],
      folders: [
        dirEntry('/Big', [
          ...many,
          dirEntry('/Big/none', []),
          dirEntry('/Big/sub', [fileEntry('/Big/sub/s.txt')]),
        ]),
      ],
    };

    // Act
    const read = await readDropped(drop, 100_000);

    // Assert
    if (read.kind !== 'ok') throw new Error('refused');
    expect(read.sources).toHaveLength(251);
    expect(read.sources[0]?.relativePath).toBe('Big/f-0.txt');
    expect(read.sources.at(-1)?.relativePath).toBe('Big/sub/s.txt');
    expect(read.emptyFolders).toEqual(['Big/none']);
  });

  it('stops at the first file over the limit and gives the running count', async () => {
    // Arrange
    const drop = {
      files: [new File(['a'], 'a.txt')],
      folders: [dirEntry('/F', [fileEntry('/F/1'), fileEntry('/F/2'), fileEntry('/F/3')])],
    };

    // Act
    const read = await readDropped(drop, 2);

    // Assert
    expect(read).toEqual({ kind: 'tooMany', count: 3 });
  });

  it('names a dropped empty folder as a folder to create', async () => {
    // Arrange
    const drop = { files: [], folders: [dirEntry('/Empty', [])] };

    // Act
    const read = await readDropped(drop, 10);

    // Assert
    expect(read).toEqual({ kind: 'ok', sources: [], emptyFolders: ['Empty'] });
  });
});
