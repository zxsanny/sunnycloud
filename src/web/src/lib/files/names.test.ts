import { describe, expect, it } from 'vitest';
import { compareCodePoints, nameKey } from './names';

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

describe('code-point order (the listing\'s COLLATE "C")', () => {
  it('puts a letter above U+FFFF after U+E000 to U+FFFF, as the server does', () => {
    // Arrange
    const astral = '\u{1F600}';
    const privateUse = '\uE000';

    // Act
    const order = compareCodePoints(privateUse, astral);

    // Assert
    expect(order).toBe(-1);
    expect(privateUse < astral).toBe(false);
  });

  it('puts a prefix first and equal strings level', () => {
    // Act
    const prefix = compareCodePoints('ab', 'abc');
    const level = compareCodePoints('abc', 'abc');

    // Assert
    expect(prefix).toBe(-1);
    expect(level).toBe(0);
  });
});
