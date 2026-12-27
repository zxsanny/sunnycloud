import { describe, expect, it } from 'vitest';
import type { ZipEntry } from '$lib/transfer';
import { makeNode } from '../../../../tests/support/treeServer';
import { planExtraction, rowsOf } from './extract';
import { newZipName, passwordProblem } from './pack';

const entry = (at: number, path: string, size = 1, encrypted = false) =>
  ({ at, path, size, encrypted, folder: path.endsWith('/') }) as ZipEntry;
const ENTRIES = [
  entry(0, 'readme.txt', 5),
  entry(1, 'trip/day 10.jpg', 10),
  entry(2, 'trip/day 2.jpg', 20, true),
  entry(3, 'trip/raw/one.dng', 30),
  entry(4, 'tripod.txt', 7),
];

describe('browsing a zip (AZ-4933)', () => {
  it('shows folders that only paths name, with the size of all that is in them', () => {
    // Act
    const top = rowsOf(ENTRIES, '');
    const trip = rowsOf(ENTRIES, 'trip');

    // Assert
    expect(top.map(({ name, folder, size, encrypted }) => [name, folder, size, encrypted])).toEqual(
      [
        ['trip', true, 60, true],
        ['readme.txt', false, 5, false],
        ['tripod.txt', false, 7, false],
      ],
    );
    expect(trip.map(({ name }) => name)).toEqual(['raw', 'day 2.jpg', 'day 10.jpg']);
  });

  it('puts one file beside the zip and anything else into a new folder', () => {
    // Arrange
    const top = rowsOf(ENTRIES, '');
    const trip = rowsOf(ENTRIES, 'trip');
    const plan = (folder: string, chosen: typeof top) => {
      const { entries, into, strip } = planExtraction(ENTRIES, folder, chosen, 'Photos.ZIP');
      return [entries.map(({ at }) => at), into, strip];
    };

    // Assert
    expect(plan('', top)).toEqual([[0, 1, 2, 3, 4], 'Photos', '']);
    expect(plan('', top.slice(0, 1))).toEqual([[1, 2, 3], 'trip', 'trip/']);
    expect(plan('trip', trip.slice(1, 2))).toEqual([[2], null, 'trip/']);
    expect(plan('trip', trip.slice(0, 2))).toEqual([[2, 3], 'Photos', 'trip/']);
  });
});

describe('the name and the password of a new zip (AZ-4934)', () => {
  it('names it after the only item and never takes a used name', () => {
    // Arrange
    const file = makeNode({ name: 'report.pdf', kind: 'file' });
    const folder = makeNode({ name: 'v1.2', kind: 'folder' });
    const taken = makeNode({ name: 'Report.zip', kind: 'file' });

    // Assert
    expect(newZipName([file], [file])).toBe('report.zip');
    expect(newZipName([file], [file, taken])).toBe('report (2).zip');
    expect(newZipName([folder], [folder])).toBe('v1.2.zip');
    expect(newZipName([file, folder], [])).toBe('Archive.zip');
  });

  it('takes only a long password that every program reads the same', () => {
    expect(passwordProblem('short')).toMatch('at least 12');
    expect(passwordProblem('довгий пароль тут')).toMatch('Latin');
    expect(passwordProblem('four random words here')).toBeUndefined();
  });
});
