/** The Latin letter of a key, for shortcuts: with a Cyrillic layout too, by where the key is. */
export function letterOf({ key, code }: KeyboardEvent): string {
  const letter = key.toLowerCase();
  const latin = letter.length > 1 || letter < '\u0080';
  return latin ? letter : (/^Key([A-Z])$/.exec(code)?.[1]?.toLowerCase() ?? letter);
}
