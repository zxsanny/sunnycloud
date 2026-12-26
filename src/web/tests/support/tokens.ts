/** The custom properties (`--name: value;`) a token stylesheet declares, by name. */
export function declarations(css: string): Map<string, string> {
  const found = new Map<string, string>();
  for (const match of css.matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/gi)) {
    const name = match[1];
    const value = match[2];
    if (name !== undefined && value !== undefined) {
      found.set(name, value.replace(/\s+/g, ' ').trim());
    }
  }
  return found;
}

/** Differences between the web copy and the design source: one line per missing, extra or changed token. */
export function tokenDrift(copy: string, source: string): string[] {
  const mine = declarations(copy);
  const theirs = declarations(source);
  const drift: string[] = [];
  for (const [name, value] of theirs) {
    const copied = mine.get(name);
    if (copied === undefined) drift.push(`${name} is missing from the copy`);
    else if (copied !== value) drift.push(`${name} differs: copy "${copied}", source "${value}"`);
  }
  for (const name of mine.keys()) {
    if (!theirs.has(name)) drift.push(`${name} is not in the source`);
  }
  return drift;
}

function hexLong(hex: string): string {
  const digits = hex.slice(1).toLowerCase();
  const full = digits.length <= 4 ? [...digits].map((d) => d + d).join('') : digits;
  return `#${full.endsWith('ff') && full.length === 8 ? full.slice(0, 6) : full}`;
}

function rgbHex(r: string, g: string, b: string, a: string | undefined): string {
  const byte = (n: number) => Math.round(n).toString(16).padStart(2, '0');
  const alpha = a === undefined ? '' : byte(Number(a) * 255);
  return hexLong(`#${byte(Number(r))}${byte(Number(g))}${byte(Number(b))}${alpha}`);
}

/**
 * One spelling for a value as the source writes it and as the minifier writes it: long lower-case hex,
 * `rgb()` as hex with alpha, no spaces next to commas and brackets, leading zeros of decimals kept. The pair of
 * variables the build writes for older browsers is spelled `light-dark()` again.
 */
export function normalizeValue(value: string): string {
  return value
    .toLowerCase()
    .replace(
      /rgb\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)\s*(?:[/,]\s*([\d.]+)\s*)?\)/g,
      (_m, r: string, g: string, b: string, a: string | undefined) => rgbHex(r, g, b, a),
    )
    .replace(/#[0-9a-f]{3,8}\b/g, hexLong)
    .replace(/(^|[^\d])\.(\d)/g, '$10.$2')
    .replace(/\s*([,()])\s*/g, '$1')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(
      /^var\(--lightningcss-light,(.*?)\) ?var\(--lightningcss-dark,(.*)\)$/,
      'light-dark($1,$2)',
    );
}

/**
 * Differences between the built stylesheet and the design source: every source token must be declared in the
 * build, and every declaration of it (a later override included) must carry the source value.
 */
export function builtTokenDrift(built: string, source: string): string[] {
  const found = new Map<string, string[]>();
  for (const match of built.matchAll(/(--[a-z0-9-]+)\s*:\s*([^;{}]+)/gi)) {
    const name = match[1] ?? '';
    found.set(name, [...(found.get(name) ?? []), match[2] ?? '']);
  }
  const drift: string[] = [];
  for (const [name, value] of declarations(source)) {
    const expected = normalizeValue(value);
    const seen = found.get(name);
    if (seen === undefined) {
      drift.push(`${name} is missing from the build`);
      continue;
    }
    for (const builtValue of seen) {
      if (normalizeValue(builtValue) !== expected) {
        drift.push(`${name} differs: build "${builtValue}", source "${value}"`);
      }
    }
  }
  return drift;
}
