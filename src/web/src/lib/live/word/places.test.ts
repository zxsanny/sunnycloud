import { expect, test } from 'vitest';
import { clean, step, wordAt } from './places';

const FAMILY = '👩‍👩‍👧';

test.each([
  ['a letter', 'abc', 1, 1, 'character', 2],
  ['a whole emoji', `a${FAMILY}b`, 1, 1, 'character', 1 + FAMILY.length],
  ['a whole emoji back', `a${FAMILY}b`, 1 + FAMILY.length, -1, 'character', 1],
  ['the end of the line', 'abc', 3, 1, 'character', null],
  ['the start of the line', 'abc', 0, -1, 'character', null],
  ['the next word', 'two words here', 1, 1, 'word', 4],
  ['the start of this word', 'two words here', 6, -1, 'word', 4],
  ['the word before', 'two words here', 4, -1, 'word', 0],
  ['the end after the last word', 'two words', 5, 1, 'word', 9],
] as const)('steps to %s', (_, line, from, way, by, to) => {
  expect(step(line, from, way, by)).toBe(to);
});

test('a double click takes the word around it', () => {
  expect(wordAt('Привіт, світе', 2)).toEqual([0, 6]);
  expect(wordAt('', 0)).toEqual([0, 0]);
});

test('text for a Word file loses what XML cannot hold and keeps the rest', () => {
  expect(clean('a\r\nb\u2028c\0\x07\td\uD800👩')).toBe('a\nb\nc\td\uFFFD👩');
});
