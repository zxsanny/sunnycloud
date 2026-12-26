import { describe, expect, it } from 'vitest';
import { coloursOn } from './colours';
import { areaName, areaOf, columnName, COLS, readSelection, ROWS, writeSelection } from './places';
import { fitGeneral, layoutParts, wrapLines } from './textLayout';
import { fromText, toText } from './tsv';

/** Every letter is ten wide. */
const measure = (text: string) => text.length * 10;
const wrap = (text: string, width: number, most?: number) =>
  wrapLines(text, width, (from, to) => (to - from) * 10, most).map(([from, to]) =>
    text.slice(from, to),
  );

describe('cells as text', () => {
  it('gives back what it wrote, with tabs, lines and quotes in the cells', () => {
    // Arrange
    const rows = [
      ['a\tb', 'c "d"', ''],
      ['two\nlines', '"', 'x'],
    ];

    // Act
    const read = fromText(toText(rows));

    // Assert
    expect(read).toEqual(rows);
  });

  it.each([
    [
      'a\tb\r\nc\td\r\n',
      [
        ['a', 'b'],
        ['c', 'd'],
      ],
    ],
    ['one', [['one']]],
    ['a\n\nb', [['a'], [''], ['b']]],
    ['5" pipe\tx', [['5" pipe', 'x']]],
    ['"open', [['"open']]],
    ['\t', [['', '']]],
  ])('reads %j as other programs mean it', (text, rows) => {
    // Act and assert
    expect(fromText(text)).toEqual(rows);
  });
});

describe('text in a cell', () => {
  it.each([
    ['one two three', 70, ['one two', 'three']],
    ['a\nb\n', 100, ['a', 'b']],
    ['abcdefgh ij', 30, ['abc', 'def', 'gh', 'ij']],
    ['long words', 1000, ['long words']],
  ])('breaks %j at %i pixels', (text, width, lines) => {
    // Act and assert
    expect(wrap(text, width)).toEqual(lines);
  });

  it('stops at the lines that are shown, however long the text is', () => {
    // Act
    const lines = wrap('x'.repeat(30_000), 10, 3);

    // Assert
    expect(lines).toEqual(['x', 'x', 'x']);
  });

  it('shows a number with fewer digits, but never as another number', () => {
    // Act and assert
    expect([
      fitGeneral(3.14159265, 50, measure),
      fitGeneral(123456, 40, measure),
      fitGeneral(0.5, 100, measure),
    ]).toEqual(['3.142', null, '0.5']);
  });

  it('fills the room between a currency sign and its number', () => {
    // Arrange: `₴* 12` with the fill after the sign, which is three bytes long.
    const layout = {
      left: 0,
      width: 100,
      parts: [{ offset: 3, kind: 'fill' as const, character: ' ' }],
    };

    // Act
    const parts = layoutParts('₴12', layout, 'right', measure, () => null);

    // Assert
    expect(parts.filter(({ text }) => text.trim() !== '')).toEqual([
      { text: '₴', x: 0 },
      { text: '12', x: 80 },
    ]);
  });

  it('shows hashes for a number that does not fit', () => {
    // Arrange
    const layout = { left: 0, width: 35, parts: [], overflow: true };

    // Act and assert
    expect(layoutParts('12345', layout, 'left', measure, () => null)).toEqual([
      { text: '###', x: 0 },
    ]);
  });
});

describe('places', () => {
  it('are named as in Excel', () => {
    // Act and assert
    expect([
      columnName(0),
      columnName(25),
      columnName(26),
      columnName(COLS - 1),
      areaName(areaOf(3, 2, 1, 0)),
      areaName(areaOf(0, 1, ROWS - 1, 1)),
    ]).toEqual(['A', 'Z', 'AA', 'XFD', 'A2:C4', 'B:B']);
  });

  it('of other people are taken only when they are places', () => {
    // Arrange
    const encode = (value: unknown) => new TextEncoder().encode(JSON.stringify(value));
    const area = areaOf(1, 2, 3, 4);

    // Act and assert
    expect(readSelection(writeSelection(5, area))).toEqual({ sheet: 5, area });
    for (const wrong of [[0, -1, 0, 0, 0], [0, 0, 0, 0], [0, 0, COLS, 0, 0], { row: 1 }, 'x']) {
      expect(readSelection(encode(wrong))).toBeNull();
    }
    expect(readSelection(Uint8Array.from([0xff, 1]))).toBeNull();
  });
});

describe('the colours of a file', () => {
  const light = (colour: string) =>
    [1, 3, 5].reduce((sum, at) => sum + parseInt(colour.slice(at, at + 2), 16), 0) / 3;

  it('stay as they are on a light page', () => {
    // Arrange
    const colour = coloursOn('rgb(255, 255, 255)', 'rgb(22, 24, 27)');

    // Act and assert
    expect([colour('#c00000'), colour('#000000')]).toEqual(['#c00000', '#000000']);
  });

  it('change light and dark on a dark page and keep their hue', () => {
    // Arrange
    const colour = coloursOn('rgb(38, 42, 47)', 'rgb(233, 236, 240)');

    // Act
    const [black, yellow] = [colour('#000000'), colour('#ffe699')];

    // Assert
    expect(colour('#ffffff')).toBe('rgb(38, 42, 47)');
    expect(light(black)).toBeGreaterThan(200);
    expect(light(yellow)).toBeLessThan(110);
    expect(parseInt(yellow.slice(1, 3), 16)).toBeGreaterThan(parseInt(yellow.slice(5, 7), 16));
  });
});
