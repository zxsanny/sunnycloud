import { describe, expect, it } from 'vitest';
import { sameWords, wordCount } from './words';

const WORDS = 'aptly french spender disown strudel unpaid';

describe('the check of the six words', () => {
  it('accepts the words with other capitals and spaces', () => {
    // Act
    const accepted = sameWords('  Aptly FRENCH spender\tdisown  strudel unpaid ', WORDS);

    // Assert
    expect(accepted).toBe(true);
  });

  it('refuses another order, a missing word and an empty suggestion', () => {
    // Act
    const outcomes = [
      sameWords('french aptly spender disown strudel unpaid', WORDS),
      sameWords('aptly french spender disown strudel', WORDS),
      sameWords('', ''),
    ];

    // Assert
    expect(outcomes).toEqual([false, false, false]);
  });

  it('counts the typed words', () => {
    // Act
    const counts = [wordCount(''), wordCount('  one  two '), wordCount(WORDS)];

    // Assert
    expect(counts).toEqual([0, 2, 6]);
  });
});
