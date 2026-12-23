import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { patternBytes } from '../../../tests/support/files';
import { memorySink } from './sinks';
import { StreamedZip, ZipWriter, crc32 } from './zip';
import { FolderNames, safeName, savedName } from './zipNames';

// AZ-4759: what the writer makes is read by a program that shares no code with it (Python's zipfile, which checks
// every checksum).
const READER = `
import json, sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
assert z.testzip() is None
print(json.dumps([[i.filename, i.file_size, i.is_dir(), list(i.date_time), i.external_attr >> 16, z.read(i).hex()[:16]] for i in z.infolist()]))
`;

function read(bytes: Uint8Array): unknown[][] {
  const folder = mkdtempSync(join(tmpdir(), 'sc-zip-'));
  try {
    writeFileSync(join(folder, 'made.zip'), bytes);
    const said = execFileSync('python3', ['-I', '-c', READER, join(folder, 'made.zip')]);
    return JSON.parse(said.toString()) as unknown[][];
  } finally {
    rmSync(folder, { recursive: true });
  }
}

const MODIFIED = new Date(2026, 11, 20, 10, 30, 8);
const TIME = [2026, 12, 20, 10, 30, 8];

async function made(limits?: { u16: number; u32: number }) {
  const zip = new ZipWriter(memorySink(), limits);
  const large = patternBytes(5_000_000);
  await zip.addFolder('Папери', MODIFIED);
  // Not awaited one by one: the entries must not mix.
  await Promise.all([
    zip.addFile('Папери/large.bin', new Blob([large]), crc32(large), MODIFIED),
    zip.addFile('empty.txt', new Blob(), crc32(new Uint8Array()), MODIFIED),
    zip.addFile('hi.txt', new Blob(['hi']), crc32(new TextEncoder().encode('hi')), MODIFIED),
  ]);
  const file = await zip.finish();
  return new Uint8Array((await file?.arrayBuffer()) ?? new ArrayBuffer(0));
}

const head = Buffer.from(patternBytes(5_000_000).slice(0, 8)).toString('hex');
const EXPECTED = [
  ['Папери/', 0, true, TIME, 0o40755, ''],
  ['Папери/large.bin', 5_000_000, false, TIME, 0o100644, head],
  ['empty.txt', 0, false, TIME, 0o100644, ''],
  ['hi.txt', 2, false, TIME, 0o100644, '6869'],
];

describe('the zip writer', () => {
  it('makes a file that another program reads: names, folders, times and every byte', async () => {
    // Act
    const entries = read(await made());

    // Assert
    expect(entries).toEqual(EXPECTED);
  });

  it('writes the fields for more than 4 GB and 65,535 entries so that another program reads them', async () => {
    // Act: with low limits every size, offset and count takes the long form.
    const bytes = await made({ u16: 2, u32: 1 });

    // Assert
    expect(read(bytes)).toEqual(EXPECTED);
    expect(Buffer.from(bytes).includes(Buffer.from([0x50, 0x4b, 6, 6]))).toBe(true);
  });

  it('fails for good after the place for the file failed', async () => {
    // Arrange
    const sink = memorySink();
    const zip = new ZipWriter({ ...sink, write: () => Promise.reject(new Error('disk full')) });

    // Act
    const first = zip.addFile('a', new Blob(['a']), 0, MODIFIED);
    const end = zip.finish();

    // Assert
    await expect(first).rejects.toThrow('disk full');
    await expect(end).rejects.toThrow('disk full');
  });
});

describe('a zip written as its files arrive', () => {
  async function streamed(limits?: { u16: number; u32: number }) {
    const zip = new StreamedZip(memorySink(), limits);
    const large = patternBytes(5_000_000);
    await zip.addFolder('Папери', MODIFIED);
    await zip.addStream('Папери/large.bin', large.length, MODIFIED, async (write) => {
      await write(large.subarray(0, 2_000_000));
      await write(large.subarray(2_000_000));
    });
    const broken = zip.addStream('lost.bin', 9, MODIFIED, async (write) => {
      await write(patternBytes(4));
      throw new Error('connection lost');
    });
    await expect(broken).rejects.toThrow('connection lost');
    await zip.addStream('empty.txt', 0, MODIFIED, async () => {});
    await zip.addStream('hi.txt', 2, MODIFIED, (write) => write(new TextEncoder().encode('hi')));
    const file = await zip.finish();
    return new Uint8Array((await file?.arrayBuffer()) ?? new ArrayBuffer(0));
  }

  it('has right checksums, and nothing of a file that failed half way', async () => {
    // Act
    const entries = read(await streamed());

    // Assert
    expect(entries).toEqual(EXPECTED);
  });

  it('keeps both in the long form for more than 4 GB', async () => {
    // Act
    const entries = read(await streamed({ u16: 2, u32: 1 }));

    // Assert
    expect(entries).toEqual(EXPECTED);
  });
});

describe('names in the zip', () => {
  it('cannot leave the folder they are unpacked into', () => {
    // Act
    const names = ['..', '.', '', '../../etc/passwd', 'a\\b', 'line\nbreak', '..hidden', 'ok.txt'];

    // Assert
    expect(names.map(safeName)).toEqual([
      '__',
      '_',
      '_',
      '.._.._etc_passwd',
      'a_b',
      'line_break',
      '..hidden',
      'ok.txt',
    ]);
  });

  it('get a number when a computer would take two for one', () => {
    // Arrange
    const names = new FolderNames();

    // Act
    const free = ['a.txt', 'A.TXT', 'a (2).txt', 'a.txt'].map((name) => names.free(name, 'file'));
    const folder = [names.free('v1.0', 'folder'), names.free('V1.0', 'folder')];

    // Assert
    expect(free).toEqual(['a.txt', 'A (2).TXT', 'a (2) (2).txt', 'a (3).txt']);
    expect(folder).toEqual(['v1.0', 'V1.0 (2)']);
  });
});

describe('names that a computer can save (AZ-4779)', () => {
  it('cuts a longer name by whole characters and keeps its extension', () => {
    // Arrange: name, what is saved. A letter of the first is 2 bytes, an emoji 4.
    const cases: [string, string][] = [
      ['Звіт.pdf', 'Звіт.pdf'],
      [`${'ї'.repeat(252)}.pdf`, `${'ї'.repeat(125)}.pdf`],
      [`${'📷'.repeat(252)}.jpg`, `${'📷'.repeat(62)}.jpg`],
      [`a.${'x'.repeat(300)}`, `a.${'x'.repeat(253)}`],
    ];

    for (const [name, expected] of cases) {
      // Act
      const saved = savedName(name, 'file');

      // Assert
      expect(saved).toBe(expected);
      expect(new TextEncoder().encode(saved).length).toBeLessThanOrEqual(255);
    }
  });

  it('leaves nothing that climbs out of the folder when a name is cut', () => {
    // Arrange: harmless whole, `..` and nothing once cut.
    const hostile = [`..${' '.repeat(254)}`, '\u3000'.repeat(256)];

    // Act
    const free = hostile.map((name) => new FolderNames().free(safeName(name), 'folder'));

    // Assert
    expect(free).toEqual(['__', '_']);
  });

  it('gives two long names that are cut to the same one a number each', () => {
    // Arrange
    const names = new FolderNames();
    const start = 'ї'.repeat(240);

    // Act
    const free = ['one', 'two'].map((end) => names.free(`${start}${end}.pdf`, 'file'));

    // Assert
    expect(free).toEqual([`${'ї'.repeat(125)}.pdf`, `${'ї'.repeat(123)} (2).pdf`]);
  });
});
