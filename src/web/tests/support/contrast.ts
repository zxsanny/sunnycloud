import { declarations } from './tokens';

export type Theme = 'light' | 'dark';

interface Rgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

function hexColour(hex: string): Rgba {
  const digits = hex.slice(1);
  const full =
    digits.length <= 4
      ? [...digits].map((d) => d + d).join('')
      : digits.length === 6
        ? `${digits}ff`
        : digits;
  const byte = (at: number) => parseInt(full.slice(at, at + 2), 16);
  return { r: byte(0), g: byte(2), b: byte(4), a: byte(6) / 255 };
}

/** `rgb(22 24 27 / 0.05)`, the only functional colour form tokens.css uses. */
function rgbColour(text: string): Rgba {
  const parts = /^rgb\(\s*([\d.]+)\s+([\d.]+)\s+([\d.]+)\s*(?:\/\s*([\d.]+)\s*)?\)$/.exec(text);
  if (parts === null) throw new Error(`not an rgb() colour: ${text}`);
  return {
    r: Number(parts[1]),
    g: Number(parts[2]),
    b: Number(parts[3]),
    a: parts[4] === undefined ? 1 : Number(parts[4]),
  };
}

/** Splits `light-dark(a, b)` at its top-level comma. */
function lightDarkArms(inner: string): [string, string] {
  let depth = 0;
  for (let at = 0; at < inner.length; at += 1) {
    const char = inner[at];
    if (char === '(') depth += 1;
    else if (char === ')') depth -= 1;
    else if (char === ',' && depth === 0)
      return [inner.slice(0, at).trim(), inner.slice(at + 1).trim()];
  }
  throw new Error(`light-dark() needs two values: ${inner}`);
}

/** The colours of a token stylesheet, resolved per theme the way `color-scheme` picks a `light-dark()` arm. */
export class TokenColours {
  private readonly values: Map<string, string>;

  constructor(css: string) {
    this.values = declarations(css);
  }

  colour(token: string, theme: Theme): Rgba {
    return this.resolve(`var(${token})`, theme, 0);
  }

  private resolve(value: string, theme: Theme, depth: number): Rgba {
    if (depth > 10) throw new Error(`token cycle at ${value}`);
    const text = value.trim();
    if (text.startsWith('#')) return hexColour(text);
    if (text.startsWith('rgb(')) return rgbColour(text);
    const lightDark = /^light-dark\((.*)\)$/.exec(text);
    if (lightDark) {
      const [light, dark] = lightDarkArms(lightDark[1] ?? '');
      return this.resolve(theme === 'light' ? light : dark, theme, depth + 1);
    }
    const reference = /^var\((--[a-z0-9-]+)\)$/.exec(text);
    if (reference) {
      const name = reference[1] ?? '';
      const next = this.values.get(name);
      if (next === undefined) throw new Error(`unknown token ${name}`);
      return this.resolve(next, theme, depth + 1);
    }
    throw new Error(`not a colour: ${text}`);
  }
}

function channel(value: number): number {
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

function luminance({ r, g, b }: Rgba): number {
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

/** A translucent foreground as it shows over an opaque background. */
function over(top: Rgba, bottom: Rgba): Rgba {
  const mix = (a: number, b: number) => a * top.a + b * (1 - top.a);
  return { r: mix(top.r, bottom.r), g: mix(top.g, bottom.g), b: mix(top.b, bottom.b), a: 1 };
}

/** WCAG 2.x contrast ratio of a colour over an opaque background. */
export function contrastRatio(foreground: Rgba, background: Rgba): number {
  const shown = foreground.a < 1 ? over(foreground, background) : foreground;
  const [hi, lo] = [luminance(shown), luminance(background)].sort((x, y) => y - x) as [
    number,
    number,
  ];
  return (hi + 0.05) / (lo + 0.05);
}
