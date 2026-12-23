export interface Finding {
  file: string;
  problem: string;
}

/**
 * String constants of the Svelte runtime, the SVG namespace and the names inside Office files:
 * never requested, only compared, printed or written into a file.
 */
const ALLOWED_URL_PREFIXES = [
  'https://svelte.dev/e/',
  'http://www.w3.org/',
  'http://schemas.openxmlformats.org/',
  'http://schemas.microsoft.com/office/',
  // The address of a link that a person types without it (`WordToolbar.svelte`).
  'https://${',
];

/**
 * Text of the editors' libraries that no page asks for: a hint in an error message, the picture of a tab mark, and the
 * font host of the Word engine, which `live/word/layout.ts` turns off (`word.ui.spec.ts` watches the requests).
 */
const UNUSED = [
  'https://github.com/yjs/yjs/issues/438',
  /https:\/\/cdn\.jsdelivr\.net\/npm\//g,
  /"\.cm-highlightTab":\{backgroundImage:`url\('data:[^`]*`/g,
];

const ABSOLUTE_URL = /https?:\/\/[^\s"'`)\\<>]+/g;

/** A `style` attribute inside a markup string of a script: Svelte clones such templates as parsed HTML. */
const TEMPLATE_STYLE = /<[a-z][a-z0-9-]*\s[^<>`]*?\bstyle\s*=/gi;
/** A `<style>` element inside a markup string of a script. */
const TEMPLATE_STYLE_ELEMENT = /<style[\s>]/gi;

/** What the CSP `script-src 'self'` and `style-src 'self'` forbid in the entry page. */
export function scanHtml(html: string, file: string): Finding[] {
  const findings: Finding[] = [];
  const add = (problem: string) => findings.push({ file, problem });

  for (const script of html.matchAll(/<script\b[^>]*>/gi)) {
    if (!/\bsrc\s*=/i.test(script[0])) add(`inline script: ${script[0]}`);
  }
  for (const tag of html.matchAll(/<[a-z][^>]*>/gi)) {
    if (/\son[a-z]+\s*=/i.test(tag[0])) add(`inline event handler: ${tag[0]}`);
    if (/\sstyle\s*=/i.test(tag[0])) add(`inline style attribute: ${tag[0]}`);
    if (/\s(?:href|src|action)\s*=\s*["']?\s*javascript:/i.test(tag[0])) {
      add(`javascript: URL: ${tag[0]}`);
    }
    if (/\s(?:href|src|action)\s*=\s*["']?\s*(?:https?:)?\/\//i.test(tag[0])) {
      add(`URL to another host: ${tag[0]}`);
    }
  }
  if (/<style\b/i.test(html)) add('inline style element');
  return findings;
}

/** Absolute URLs in a built script or stylesheet, apart from the runtime constants above. */
export function scanAsset(raw: string, file: string): Finding[] {
  const findings: Finding[] = [];
  // Comments are never requested (the Tailwind banner names its home page).
  const text = file.endsWith('.css')
    ? raw.replace(/\/\*[\s\S]*?\*\//g, '')
    : UNUSED.reduce<string>((rest, unused) => rest.replace(unused, ''), raw);
  for (const url of text.matchAll(ABSOLUTE_URL)) {
    if (!ALLOWED_URL_PREFIXES.some((prefix) => url[0].startsWith(prefix))) {
      findings.push({ file, problem: `URL to another host: ${url[0]}` });
    }
  }
  if (file.endsWith('.js')) {
    for (const tag of text.matchAll(TEMPLATE_STYLE)) {
      findings.push({ file, problem: `inline style attribute in a template: ${tag[0]}` });
    }
    for (const tag of text.matchAll(TEMPLATE_STYLE_ELEMENT)) {
      findings.push({ file, problem: `inline style element in a template: ${tag[0]}` });
    }
  }
  if (/url\(\s*["']?data:/i.test(text)) {
    findings.push({ file, problem: 'data: URL in a stylesheet (blocked by the CSP for fonts)' });
  }
  return findings;
}
