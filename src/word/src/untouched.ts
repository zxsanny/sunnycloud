// The last word on a saved document: everything nobody touched has to be in it. The engine keeps the bytes of untouched
// paragraphs in most documents, but sometimes it writes a whole part anew, and details it does not know are gone then.

import { attribute, elements, named, parse, type Element } from './xml.ts';

export type Parts = Record<string, Uint8Array>;

export interface Edited {
  /** The places of the edited paragraphs among all `w:p` of a part, nested ones included. */
  paragraphs: Map<string, Set<number>>;
  /** The places of those that are gone. */
  removed: Map<string, Set<number>>;
  /** The places of those that are still there. A table that has none of them and some that are gone may be gone too. */
  left: Map<string, Set<number>>;
  /** Paragraphs some of whose text was deleted, and maybe with it what nobody sees. */
  shortened: Map<string, Set<number>>;
}

/** Statistics and dates, made again by the programs that save. */
const DERIVED = new Set(['docProps/core.xml', 'docProps/app.xml']);
/** Notes of a program to itself: where its spelling check stood, and where a page ended when it last looked. */
const NOTES = new Set(['w:proofErr', 'w:lastRenderedPageBreak']);
/** Says nothing when it is empty. */
const PROPERTIES = new Set(['w:pPr', 'w:rPr']);
const TEXTS = new Set(['w:t', 'w:delText', 'w:instrText', 'w:delInstrText', 'm:t']);
const IDS = /^(?:w:rsid\w*|w14:paraId|w14:textId|xml:space)$/;
/** Parts that are a text, where the order counts. Others are lists of entries with a name or number each. */
const FLOWS = new Set(['w:document', 'w:hdr', 'w:ftr']);
/** What an edited paragraph may have in it that no person sees in the editor. When it is gone, nobody deleted it. */
const UNSEEN = ['w:ptab', 'w:permStart', 'w:permEnd', 'w:customXml', 'w:smartTag'];

const decoder = new TextDecoder();

/** The parts of the package that lost something; empty when none did. */
export function lostParts(original: Parts, saved: Parts, edited: Edited): string[] {
  return Object.keys(original).filter((name) => {
    if (name.endsWith('/') || DERIVED.has(name)) return false;
    const before = original[name]!;
    const after = saved[name];
    if (after === undefined) return true;
    if (isSame(before, after)) return false;
    const from = parse(decoder.decode(before));
    const to = parse(decoder.decode(after));
    if (!from || !to || from.name !== to.name || !keepsRoot(from, to)) return true;
    const [touched, removed] = [edited.paragraphs.get(name), edited.removed.get(name)];
    return touched || removed || FLOWS.has(from.name)
      ? !inOrder(units(from, touched, removed, edited.left.get(name)), units(to)) ||
          !keepsUnseen(
            from,
            to,
            new Set([...(removed ?? []), ...(edited.shortened.get(name) ?? [])]),
          )
      : !keepsEntries(from, to);
  });
}

/** A new paragraph gets an id, whose namespace the root element has to name, and to list as ignorable. */
function keepsRoot(from: Element, to: Element): boolean {
  const have = new Map(to.attributes);
  return from.attributes.every(([name, value]) => {
    const now = have.get(name);
    if (now === undefined || !name.endsWith(':Ignorable')) return now === value;
    const prefixes = new Set(now.split(/\s+/));
    return value.split(/\s+/).every((prefix) => prefixes.has(prefix));
  });
}

/** A list, such as the numberings or the relationships: entries may be added, none may go. */
function keepsEntries(from: Element, to: Element): boolean {
  const have = new Set(elements(to).map(written));
  return elements(from).every((entry) => have.has(written(entry)));
}

function keepsUnseen(from: Element, to: Element, deleted: Set<number>): boolean {
  const gone = named(from, 'w:p').filter((_, ordinal) => deleted.has(ordinal));
  return UNSEEN.every((name) => {
    const without = gone.reduce((sum, paragraph) => sum + named(paragraph, name).length, 0);
    return named(to, name).length >= named(from, name).length - without;
  });
}

function inOrder(wanted: string[], have: string[]): boolean {
  let at = 0;
  return wanted.every((unit) => {
    at = have.indexOf(unit, at) + 1;
    return at > 0;
  });
}

/** What a text part consists of, in its order: each paragraph as a whole, without the touched and removed ones, and
 *  the tags and properties of the tables and blocks around them. */
function units(
  root: Element,
  touched = new Set<number>(),
  removed = new Set<number>(),
  left = new Set<number>(),
): string[] {
  const found: string[] = [];
  let ordinal = 0;
  const visit = (element: Element) => {
    const paragraphs = count(element);
    if (element.name === 'w:p' || paragraphs === 0) {
      const own = range(ordinal, paragraphs);
      ordinal += paragraphs;
      const text = written(element);
      if (text && !own.some((at) => touched.has(at)) && !removed.has(own[0]!)) found.push(text);
      return;
    }
    const inside = range(ordinal, paragraphs);
    if (inside.some((at) => removed.has(at)) && !inside.some((at) => left.has(at))) {
      ordinal += paragraphs;
      return;
    }
    found.push(start(element));
    elements(element).forEach(visit);
    found.push(`</${element.name}>`);
  };
  elements(root).forEach(visit);
  return found;
}

const range = (from: number, length: number) => Array.from({ length }, (_, index) => from + index);

function count(element: Element): number {
  const inside = elements(element).reduce((sum, child) => sum + count(child), 0);
  return element.name === 'w:p' ? inside + 1 : inside;
}

/** The element as one text; the same for two that say the same. */
function written(element: Element): string {
  if (NOTES.has(element.name)) return '';
  // Without this mark, programs leave out the spaces at both ends.
  const trimmed = element.name === 'w:t' && attribute(element, 'xml:space') !== 'preserve';
  const content = element.content.map((child) => {
    if (typeof child !== 'string') return written(child);
    if (trimmed) child = child.trim();
    // Line breaks and indents between elements.
    return TEXTS.has(element.name) || child.trim()
      ? child.replace(/[<&]/g, (c) => (c === '<' ? '&lt;' : '&amp;'))
      : '';
  });
  const inside = content.join('');
  const tag = start(element);
  if (!inside && PROPERTIES.has(element.name) && tag === `<${element.name}>`) return '';
  return `${tag}${inside}</${element.name}>`;
}

function start({ name, attributes }: Element): string {
  const kept = attributes.filter(([key]) => !IDS.test(key));
  return `<${[name, ...kept.map(([key, value]) => `${key}=${JSON.stringify(value)}`)].join(' ')}>`;
}

/** Without `Buffer`: this also runs in the page. */
function isSame(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) return false;
  for (let at = 0; at < a.length; at += 1) if (a[at] !== b[at]) return false;
  return true;
}
