/**
 * The server's name key (`src/shared/names/src/key.rs`: NFC, Unicode full case folding, NFC again); two names with
 * the same key cannot share a folder, and a folder lists its children in key order. JavaScript has no case folding,
 * so each code point is lower-, upper- and again lower-cased. That equals the fold for the cases that matter in names
 * (`ß` and `ẞ` → `ss`, `ſ` → `s`, `ς` → `σ`, `İ` → `i` + U+0307), with one exception kept by hand: dotless `ı` stays
 * `ı` (the fold keeps it; the round trip would make it `i`). What still differs: letters newer than the browser's
 * Unicode tables (the server pins Unicode 18.0), and any fold that is not a case round trip. A difference only means
 * an existing folder is not found (the selection then fails with "Try again") or a new row is placed a little off
 * until the next load; a wrong folder is never used, since the server decides the conflict.
 */
export function nameKey(name: string): string {
  let folded = '';
  for (const char of name.normalize('NFC')) {
    folded += char === 'ı' ? char : char.toLowerCase().toUpperCase().toLowerCase();
  }
  return folded.normalize('NFC');
}

/**
 * Code-point order, the order of `COLLATE "C"` on UTF-8 that the listing pages by (`ORDER BY n.name_key`). The
 * plain `<` of JavaScript compares UTF-16 code units, which puts a letter above U+FFFF before U+E000–U+FFFF.
 */
export function compareCodePoints(a: string, b: string): number {
  let at = 0;
  while (at < a.length && at < b.length) {
    const left = a.codePointAt(at) ?? 0;
    const right = b.codePointAt(at) ?? 0;
    if (left !== right) return left < right ? -1 : 1;
    at += left > 0xffff ? 2 : 1;
  }
  return Math.sign(a.length - b.length);
}
