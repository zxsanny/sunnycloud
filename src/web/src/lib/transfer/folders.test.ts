import { describe, expect, it } from 'vitest';
import { json, problem } from '../../../tests/support/http';
import { pageApi } from '../../../tests/support/inProcessWorker';
import { UploadServer } from '../../../tests/support/uploadServer';
import { FolderMaker, nameKey } from './folders';

// Batch 150 review F2: an existing folder is found by the server's name key (NFC, case fold), not by exact text.

const PARENT = '0190aaaa-0000-7000-8000-00000000f001';
const HELD = '0190cccc-0000-7000-8000-000000000001';

/** A folder whose `POST /nodes` is refused as taken, holding one child of the given name and kind. */
function takenBy(name: string, kind: 'file' | 'folder') {
  const server = new UploadServer();
  server.faults.push((_request, route) => {
    if (route === 'POST /api/v1/nodes') return problem(409, 'name_conflict');
    if (route === 'GET /api/v1/nodes/:id/children') {
      return json({ items: [{ node_id: HELD, name, kind, state: 'live' }], next: null });
    }
    return undefined;
  });
  return new FolderMaker(pageApi(server), PARENT);
}

describe('the name key', () => {
  it('folds case and normalises the way the server does', () => {
    // Arrange
    const pairs = [
      ['Photos', 'photos'],
      ['Café', 'Café'],
      ['Straße', 'STRASSE'],
      ['ẞ', 'ss'],
      ['ſ', 's'],
      ['ΣΟΦΟΣ', 'σοφος'],
      ['İ', 'i̇'],
    ];

    // Act
    const keys = pairs.map(([a, b]) => [nameKey(a ?? ''), nameKey(b ?? '')]);

    // Assert
    for (const [a, b] of keys) expect(a).toBe(b);
  });

  it('keeps dotless ı apart from i, as the fold does', () => {
    // Act
    const dotless = nameKey('ı');

    // Assert
    expect(dotless).not.toBe(nameKey('i'));
    expect(nameKey('I')).toBe(nameKey('i'));
  });
});

describe('a folder name already taken', () => {
  it('adds to the folder whose name differs only in case', async () => {
    // Arrange
    const maker = takenBy('photos', 'folder');

    // Act
    const made = await maker.ensure('Photos');

    // Assert
    expect(made).toEqual({ ok: true, value: HELD });
  });

  it('adds to the folder whose name is the same text in another Unicode form (NFD)', async () => {
    // Arrange
    const maker = takenBy('Café', 'folder');

    // Act
    const made = await maker.ensure('Café');

    // Assert
    expect(made).toEqual({ ok: true, value: HELD });
  });

  it('refuses the folder when a file holds the name in another case', async () => {
    // Arrange
    const maker = takenBy('PHOTOS', 'file');

    // Act
    const made = await maker.ensure('Photos');

    // Assert
    expect(made).toEqual({
      ok: false,
      error: {
        code: 'Failed',
        text: 'The folder "Photos" could not be created: a file with that name is already there.',
      },
    });
  });
});
