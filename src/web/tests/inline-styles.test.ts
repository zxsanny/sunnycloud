import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import CircleCheck from '@lucide/svelte/icons/circle-check';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { createRawSnippet, type Component } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { NoticeArea, notices } from '$lib/notices';
import {
  Banner,
  BrandMark,
  Button,
  Chip,
  CopyButton,
  EmptyState,
  Field,
  ProgressBar,
  Skeleton,
  ThemeToggle,
} from '$lib/ui';
import ModalHarness from '../src/lib/ui/fixtures/ModalHarness.svelte';
import ShellHarness from '../src/pages/shell/fixtures/ShellHarness.svelte';
import { account, json, stubServer } from './support/http';

const text = (value: string) => createRawSnippet(() => ({ render: () => `<span>${value}</span>` }));

/** What `style-src 'self'` and `script-src 'self'` would block or flag in a rendered tree. */
function inlineFindings(root: ParentNode): string[] {
  const found: string[] = [];
  for (const element of root.querySelectorAll('*')) {
    if (element.hasAttribute('style')) found.push(`style attribute on <${element.localName}>`);
    for (const attribute of element.attributes) {
      if (/^on/i.test(attribute.name)) found.push(`${attribute.name} on <${element.localName}>`);
    }
  }
  for (const element of root.querySelectorAll('style'))
    found.push(`<style> ${element.textContent}`);
  for (const element of root.querySelectorAll('script')) found.push(`<script> ${element.src}`);
  return found;
}

type Props = Record<string, unknown>;
type Case = [string, Component<Props>, Props];

/** The table renders different components; each case carries props that fit its component. */
const any = (component: unknown) => component as Component<Props>;

const COMPONENTS: Case[] = [
  ...(['info', 'success', 'warning', 'danger'] as const).map((variant): Case => [
    `banner ${variant}`,
    any(Banner),
    { variant, children: text('Message'), action: text('Act') },
  ]),
  ['brand mark', any(BrandMark), {}],
  ...(['primary', 'secondary', 'ghost', 'danger', 'danger-ghost'] as const).flatMap((variant) =>
    (['sm', 'md', 'lg'] as const).map((size): Case => [
      `button ${variant} ${size}`,
      any(Button),
      { variant, size, children: text('Go') },
    ]),
  ),
  ['button loading', any(Button), { loading: true, children: text('Go') }],
  [
    'button disabled',
    any(Button),
    { disabled: true, disabledReason: 'Not now', children: text('Go') },
  ],
  ...(['neutral', 'highlight', 'info', 'success', 'warning', 'danger'] as const).map(
    (variant): Case => [
      `chip ${variant}`,
      any(Chip),
      { variant, icon: CircleCheck, children: text('Chip') },
    ],
  ),
  ['copy button', any(CopyButton), { text: 'r-1', label: 'Copy reference' }],
  ['empty state', any(EmptyState), { title: 'Empty', children: text('Nothing') }],
  ['field', any(Field), { label: 'Name', helper: 'Help' }],
  ['field in error', any(Field), { label: 'Code', error: 'Wrong', mono: true }],
  ['progress bar', any(ProgressBar), { value: 43, label: 'Upload' }],
  ['progress bar paused', any(ProgressBar), { value: 71, label: 'Upload', paused: true }],
  ['skeleton', any(Skeleton), { class: 'h-3 w-20' }],
  ['theme toggle', any(ThemeToggle), {}],
];

afterEach(() => {
  document.documentElement.removeAttribute('data-theme');
  notices.items = [];
  vi.unstubAllGlobals();
});

describe.each(['light', 'dark'])(
  'the rendered DOM in the %s theme has no inline style or script (AC-4)',
  (theme) => {
    it.each(COMPONENTS)('%s', (_name, component, props) => {
      // Arrange
      document.documentElement.dataset.theme = theme;

      // Act
      render(component, props);

      // Assert
      expect(inlineFindings(document)).toEqual([]);
    });

    it('the open modal', async () => {
      // Arrange
      document.documentElement.dataset.theme = theme;
      render(ModalHarness);

      // Act
      await userEvent.setup().click(screen.getByRole('button', { name: 'Rename…' }));

      // Assert
      expect(screen.getByRole('dialog')).toBeInTheDocument();
      expect(inlineFindings(document)).toEqual([]);
    });

    it('the app shell with its drawer, account menu, storage meter and notices', async () => {
      // Arrange
      document.documentElement.dataset.theme = theme;
      stubServer({
        'GET /api/v1/accounts/me': json({ ...account, role: 'admin' }),
        'GET /api/v1/accounts/me/quota': json(account.quota),
      });
      notices.show({
        key: 's',
        variant: 'danger',
        title: 'Error.',
        text: 'Ref:',
        requestId: 'r-1',
      });
      const user = userEvent.setup();
      render(NoticeArea);
      render(ShellHarness, { withPanel: true });

      // Act
      await user.click(await screen.findByRole('button', { name: 'Account menu for Marta Hryn' }));
      await user.click(screen.getByRole('button', { name: 'Open navigation' }));
      await screen.findAllByRole('progressbar', { name: 'Storage used' });

      // Assert
      expect(inlineFindings(document)).toEqual([]);
    });
  },
);

describe('the scanner of the rendered DOM, on seeded violations', () => {
  it.each([
    ['<div style="color:red"></div>', 'style attribute on <div>'],
    ['<img src="/a.png" onerror="x()">', 'onerror on <img>'],
    ['<style>a{}</style>', '<style> a{}'],
  ])('finds %s', (html, expected) => {
    // Arrange
    const root = document.createElement('div');
    root.innerHTML = html;

    // Act
    const found = inlineFindings(root);

    // Assert
    expect(found).toEqual([expected]);
  });

  it('finds a style written through the CSSOM, which the shared components never do', () => {
    // Arrange
    const root = document.createElement('div');
    root.append(document.createElement('span'));
    (root.firstElementChild as HTMLElement).style.width = '40%';

    // Act
    const found = inlineFindings(root);

    // Assert
    expect(found).toEqual(['style attribute on <span>']);
  });
});

describe('the focus ring (AC-6)', () => {
  it('is a 2 px ring in the focus token with a 2 px offset on every element on keyboard focus', () => {
    // Arrange
    const css = readFileSync(join(process.cwd(), 'src/styles/app.css'), 'utf8');

    // Act
    const rule = /:focus-visible\s*\{([^}]*)\}/.exec(css)?.[1] ?? '';

    // Assert
    expect(rule).toContain('outline: 2px solid var(--focus-ring)');
    expect(rule).toContain('outline-offset: 2px');
  });

  it('is never removed: no component switches the outline off', () => {
    // Arrange
    const files = (function walk(dir: string): string[] {
      return readdirSync(dir).flatMap((name) => {
        const path = join(dir, name);
        return statSync(path).isDirectory() ? walk(path) : name.endsWith('.svelte') ? [path] : [];
      });
    })(join(process.cwd(), 'src'));

    // Act
    const found = files.filter((file) =>
      /(?:^|[\s:"'])outline-(?:none|0|hidden)(?![\w-])/.test(readFileSync(file, 'utf8')),
    );

    // Assert
    expect(files.length).toBeGreaterThan(20);
    expect(found).toEqual([]);
  });
});
