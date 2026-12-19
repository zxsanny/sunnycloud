/** How the six suggested words are chosen: as the vault core made them, or the person's own passphrase. */
export type PassphraseMode = 'words' | 'own';

/** The words as a person types them: case and the spaces between them do not count. */
export function sameWords(typed: string, words: string): boolean {
  const normal = (text: string) => text.trim().toLowerCase().split(/\s+/).join(' ');
  return words !== '' && normal(typed) === normal(words);
}

/** How many words were typed, for when to say that they differ. */
export const wordCount = (text: string) => text.split(/\s+/).filter(Boolean).length;
