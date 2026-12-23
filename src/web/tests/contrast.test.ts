import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { contrastRatio, TokenColours, type Theme } from './support/contrast';

// Vitest runs from the project root. The values are the web copy, which the drift check holds equal to the source.
const tokens = new TokenColours(readFileSync(join(process.cwd(), 'src/styles/tokens.css'), 'utf8'));
const THEMES: Theme[] = ['light', 'dark'];

const TEXT = 4.5;
const NON_TEXT = 3;

/** The text, border and focus pairs of DESIGN.md section 2, with the WCAG 2.x minimum of each. */
const PAIRS: { what: string; fg: string; bg: string; min: number }[] = [
  ...['--bg-page', '--bg-surface', '--bg-raised', '--bg-sunken'].map((bg) => ({
    what: 'body text',
    fg: '--text-primary',
    bg,
    min: TEXT,
  })),
  ...['--bg-page', '--bg-surface', '--bg-raised', '--bg-sunken'].map((bg) => ({
    what: 'secondary text',
    fg: '--text-secondary',
    bg,
    min: TEXT,
  })),
  ...['--bg-page', '--bg-surface'].map((bg) => ({
    what: 'tertiary text',
    fg: '--text-tertiary',
    bg,
    min: TEXT,
  })),
  ...['--action', '--action-hover', '--action-active'].map((bg) => ({
    what: 'primary button text',
    fg: '--btn-primary-text',
    bg,
    min: TEXT,
  })),
  { what: 'danger button text', fg: '--btn-danger-text', bg: '--btn-danger-bg', min: TEXT },
  {
    what: 'danger button text on hover',
    fg: '--btn-danger-text',
    bg: '--on-danger-bg',
    min: TEXT,
  },
  ...['--bg-page', '--bg-surface', '--bg-raised'].map((bg) => ({
    what: 'link',
    fg: '--link',
    bg,
    min: TEXT,
  })),
  ...['--text-tertiary', '--success', '--danger', '--warning', '--link', '--on-action-subtle'].map(
    (fg) => ({ what: 'coloured code', fg, bg: '--bg-surface', min: TEXT }),
  ),
  ...['--action', '--success', '--warning', '--danger', '--text-secondary', '--action-active'].map(
    (bg) => ({ what: "a person's name at their cursor", fg: '--on-action', bg, min: TEXT }),
  ),
  {
    what: 'info banner and active nav',
    fg: '--on-action-subtle',
    bg: '--action-subtle',
    min: TEXT,
  },
  { what: 'success banner', fg: '--success', bg: '--success-bg', min: TEXT },
  { what: 'warning banner', fg: '--on-warning-bg', bg: '--warning-bg', min: TEXT },
  { what: 'danger banner', fg: '--on-danger-bg', bg: '--danger-bg', min: TEXT },
  { what: 'highlight chip', fg: '--on-sun', bg: '--sun-fill', min: TEXT },
  ...['--bg-surface', '--bg-raised'].flatMap((bg) =>
    ['--success', '--warning', '--danger'].map((fg) => ({
      what: 'status text',
      fg,
      bg,
      min: TEXT,
    })),
  ),
  { what: 'input border', fg: '--input-border', bg: '--input-bg', min: NON_TEXT },
  { what: 'input border', fg: '--input-border', bg: '--bg-surface', min: NON_TEXT },
  ...['--bg-page', '--bg-surface', '--bg-raised'].map((bg) => ({
    what: 'focus ring',
    fg: '--focus-ring',
    bg,
    min: NON_TEXT,
  })),
];

const ratio = (fg: string, bg: string, theme: Theme) =>
  contrastRatio(tokens.colour(fg, theme), tokens.colour(bg, theme));

describe('the token colours meet WCAG contrast in both themes', () => {
  it.each(THEMES.flatMap((theme) => PAIRS.map((pair) => ({ theme, ...pair }))))(
    '$theme: $what $fg on $bg reaches $min:1',
    ({ theme, fg, bg, min }) => {
      // Act
      const measured = ratio(fg, bg, theme);

      // Assert
      expect(measured).toBeGreaterThanOrEqual(min);
    },
  );

  // Owner decision D17 (_docs/OPERATOR_TODO.md): DESIGN.md section 2 says tertiary text is "still 4.5:1" for
  // placeholders and disabled labels, but the approved tokens measure below it in these three pairs. The cases pin
  // the measured values; they fail (and must be rewritten as 4.5:1 checks) when the owner changes a token value.
  it.each([
    {
      what: 'a placeholder (tertiary on the input fill)',
      bg: '--input-bg',
      theme: 'dark',
      expected: 4.37,
    },
    {
      what: 'a disabled label (tertiary on sunken)',
      bg: '--bg-sunken',
      theme: 'light',
      expected: 4.43,
    },
    {
      what: 'a disabled label (tertiary on sunken)',
      bg: '--bg-sunken',
      theme: 'dark',
      expected: 3.74,
    },
  ] as const)(
    '$theme: $what measures $expected:1, under 4.5:1 until D17 is decided',
    ({ bg, theme, expected }) => {
      // Act
      const measured = ratio('--text-tertiary', bg, theme);

      // Assert
      expect(measured).toBeCloseTo(expected, 2);
      expect(measured).toBeLessThan(TEXT);
    },
  );

  it('keeps the placeholder at 4.5:1 in the light theme', () => {
    // Act
    const measured = ratio('--text-tertiary', '--input-bg', 'light');

    // Assert
    expect(measured).toBeGreaterThanOrEqual(TEXT);
  });
});

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sources(path);
    return /\.(svelte|ts)$/.test(name) && !name.endsWith('.test.ts') ? [path] : [];
  });
}

/** Utility classes that paint text in a yellow token or a yellow primitive. */
const YELLOW_TEXT = /\btext-(?:sun|sun-fill|sun-strong|\[[^\]]*--s-\d+[^\]]*\])(?![\w-])/g;

describe('yellow is never text on a light background', () => {
  it('is too light to be text there: the sun tokens stay under 3:1 on the light surfaces', () => {
    // Act
    const measured = ['--bg-page', '--bg-surface', '--bg-raised'].flatMap((bg) =>
      ['--sun', '--sun-fill'].map((fg) => ratio(fg, bg, 'light')),
    );

    // Assert
    expect(Math.max(...measured)).toBeLessThan(NON_TEXT);
  });

  it('is not used as a text colour anywhere in the app', () => {
    // Arrange
    const files = sources(join(process.cwd(), 'src'));

    // Act
    const found = files.flatMap((file) =>
      [...readFileSync(file, 'utf8').matchAll(YELLOW_TEXT)].map((m) => `${file}: ${m[0]}`),
    );

    // Assert
    expect(files.length).toBeGreaterThan(20);
    expect(found).toEqual([]);
  });

  it.each(['text-sun', 'text-sun-fill', 'text-sun-strong', 'text-[var(--s-500)]'])(
    'finds %s in a seeded component',
    (cls) => {
      // Act
      const found = [...`<span class="font-bold ${cls}">New</span>`.matchAll(YELLOW_TEXT)];

      // Assert
      expect(found.map((m) => m[0])).toEqual([cls]);
    },
  );

  it('allows the dark text that sits on a yellow chip', () => {
    // Act
    const found = [...'<span class="bg-sun-fill text-sun-on">Admin</span>'.matchAll(YELLOW_TEXT)];

    // Assert
    expect(found).toEqual([]);
  });
});
