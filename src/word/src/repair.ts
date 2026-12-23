// What the engine leaves out, put back from the original. It writes some parts anew as a whole, and then drops every
// detail it does not know; and when it writes an edited paragraph, it drops the page break after it, part of what a
// picture says and some settings of the paragraph. Only what nobody changed is put back: what people did change is in
// the session, and there the original is compared with it.

import type { Content, Paragraph } from './content.ts';
import type { Edited, Parts } from './untouched.ts';
import { attribute, elements, named, parse, replaced, type Element } from './xml.ts';

/** The three states of a document and the parts of the first and the last. */
export interface Versions {
  before: Content;
  live: Content;
  saved: Content;
  source: Parts;
  parts: Parts;
  edited: Edited;
}

/** A paragraph of the source and the same one of the saved part. */
interface Pair {
  before: number;
  after: number;
  live: Paragraph;
  now: Paragraph;
}

interface Text {
  from: number;
  to: number;
  text: string;
}

const PICTURES = new Set(['mc:AlternateContent', 'w:drawing', 'w:pict', 'w:object']);
const CONTAINERS = new Set(['w:tbl', 'w:tr', 'w:tc', 'w:sdt']);
/** What those say about themselves. A document in which somebody changed it is refused before. */
const SETTINGS = new Set([
  'w:tblPr',
  'w:tblGrid',
  'w:tblPrEx',
  'w:trPr',
  'w:tcPr',
  'w:sdtPr',
  'w:sdtEndPr',
]);
/** The settings of a paragraph in the order the format wants them. */
const ORDER = (
  'pStyle keepNext keepLines pageBreakBefore framePr widowControl numPr suppressLineNumbers pBdr shd tabs ' +
  'suppressAutoHyphens kinsoku wordWrap overflowPunct topLinePunct autoSpaceDE autoSpaceDN bidi adjustRightInd ' +
  'snapToGrid spacing ind contextualSpacing mirrorIndents suppressOverlap jc textDirection textAlignment ' +
  'textboxTightWrap outlineLvl divId cnfStyle rPr sectPr pPrChange'
).split(' ');
/** Those of them the engine does not know, so nobody can have changed them. */
const UNKNOWN = new Set(
  [
    'kinsoku',
    'wordWrap',
    'overflowPunct',
    'topLinePunct',
    'mirrorIndents',
    'suppressOverlap',
    'textDirection',
  ].concat(['textAlignment', 'textboxTightWrap', 'divId', 'cnfStyle']),
);

const encoder = new TextEncoder();
const decoder = new TextDecoder();

const markup = (xml: string, { at }: Element) => xml.slice(at[0], at[3]);
const over = ({ at }: Element, text: string): Text => ({ from: at[0], to: at[3], text });

/** Every untouched paragraph as the original has it, and so the tables and blocks around them. */
export function withUntouched(versions: Versions): Parts {
  return paired(versions, (source, xml, pairs, name) => {
    const touched = versions.edited.paragraphs.get(name);
    const [old, now] = [withContainers(source.root), withContainers(xml.root)];
    const live = new Set(pairs.map(({ after }) => now[after]?.paragraph));
    const places = new Map<Element, string>();
    const covered = new Set<Element>();
    for (const { before, after } of pairs) {
      const [was, is] = [old[before], now[after]];
      if (!was || !is) continue;
      if (!touched?.has(before)) places.set(is.paragraph, markup(source.text, was.paragraph));
      if (names(was.containers) !== names(is.containers)) continue;
      for (const [depth, container] of is.containers.entries()) {
        if (covered.has(container)) continue;
        covered.add(container);
        const own = was.containers[depth]!;
        const [cells, ownCells] = [
          elements(container).filter(isCell),
          elements(own).filter(isCell),
        ];
        for (const [index, cell] of cells.length === ownCells.length ? cells.entries() : []) {
          // A cell that another one covers is in no text; the editor does not know that it is there.
          const hidden = !named(cell, 'w:p').some((paragraph) => live.has(paragraph));
          if (hidden) places.set(cell, markup(source.text, ownCells[index]!));
        }
        for (const settings of elements(container).filter((child) => SETTINGS.has(child.name))) {
          const same = elements(own).find((child) => child.name === settings.name);
          if (same) places.set(settings, markup(source.text, same));
        }
      }
    }
    return [...places].map(([element, text]) => over(element, text));
  });
}

/** Every picture nobody changed as the original has it, wherever its paragraph went. */
export function withPictures(versions: Versions): Parts {
  const known = new Map<string, Set<string>>();
  const sources = new Map<string, { text: string; all: Element[] }>();
  for (const { place, pictures: described } of versions.before.paragraphs) {
    if (!place || described.length === 0) continue;
    let source = sources.get(place.part);
    if (!source) {
      const text = decoder.decode(versions.source[place.part]);
      const root = parse(text);
      source = { text, all: root ? named(root, 'w:p') : [] };
      sources.set(place.part, source);
    }
    const drawn = pictures(source.all[place.ordinal]);
    if (drawn.length !== described.length) continue;
    described.forEach((one, index) => {
      known.set(one, (known.get(one) ?? new Set()).add(markup(source.text, drawn[index]!)));
    });
  }
  if (known.size === 0) return versions.parts;
  return broughtTogether(versions, (xml, pairs) => {
    const all = named(xml.root, 'w:p');
    return pairs.flatMap(({ after, live }) => {
      const drawn = pictures(all[after]);
      if (drawn.length !== live.pictures.length) return [];
      return drawn.flatMap((picture, index) => {
        const originals = known.get(live.pictures[index]!);
        // Two that the engine cannot tell apart, while the file can: neither is put in the place of the other.
        if (originals?.size !== 1) return [];
        return [over(picture, [...originals][0]!)];
      });
    });
  });
}

/** The settings of each edited paragraph: all of the original ones when nobody changed any, else those the engine does
 *  not know. */
export function withSettings(versions: Versions): Parts {
  const before = new Map(versions.before.paragraphs.map((one) => [key(one), one]));
  return paired(versions, (source, xml, pairs) => {
    const [old, now] = [named(source.root, 'w:p'), named(xml.root, 'w:p')];
    return pairs.flatMap(({ before: ordinal, after, live }) => {
      const [was, is] = [old[ordinal], now[after]].map((one) => one && settingsOf(one));
      const paragraph = now[after];
      if (!was || !paragraph) return [];
      const [own, have] = [elements(was), is ? elements(is) : []];
      const has = (all: Element[], name: string) => all.some((child) => child.name === name);
      // The end of a section goes with the last line when a paragraph is split.
      const sameSection = has(own, 'w:sectPr') === has(have, 'w:sectPr');
      if (sameSection && settings(before.get(key(live))) === settings(live)) {
        return [
          is
            ? over(is, markup(source.text, was))
            : first(paragraph, xml.text, markup(source.text, was)),
        ];
      }
      const missing = own.filter(({ name }) => UNKNOWN.has(name.slice(2)) && !has(have, name));
      if (missing.length === 0) return [];
      const all = [
        ...have.map((one) => ({ one, text: xml.text })),
        ...missing.map((one) => ({ one, text: source.text })),
      ]
        .sort((a, b) => ORDER.indexOf(a.one.name.slice(2)) - ORDER.indexOf(b.one.name.slice(2)))
        .map(({ one, text }) => markup(text, one));
      const text = `<w:pPr>${all.join('')}</w:pPr>`;
      return [is ? over(is, text) : first(paragraph, xml.text, text)];
    });
  });
}

/** A page or column break wherever the edited document has one, and nowhere else. A paragraph whose break went to
 *  another one, as when it was split, joins the edited ones. */
export function withBreaks(versions: Versions): Parts {
  const { paragraphs: touched } = versions.edited;
  return broughtTogether(versions, (xml, pairs) => {
    const all = named(xml.root, 'w:p');
    return pairs.flatMap(({ after, live, now }) => {
      const same = now.leading === live.leading && now.breaks.join() === live.breaks.join();
      if (same || !all[after]) return [];
      if (live.place)
        touched.set(
          live.place.part,
          (touched.get(live.place.part) ?? new Set()).add(live.place.ordinal),
        );
      return [over(all[after], rebroken(markup(xml.text, all[after]), live, now))];
    });
  });
}

/** Without the note where a page ended, which the engine writes in a place where no program expects it. */
export function withoutPageNotes(parts: Parts): Parts {
  return changed(parts, (xml) => xml.replaceAll('<w:lastRenderedPageBreak/><w:rPr>', '<w:rPr>'));
}

/** The paragraph with other breaks before and after its text. */
function rebroken(xml: string, wanted: Paragraph, have: Paragraph): string {
  const whole = opened(xml);
  const paragraph = parse(whole)!;
  const old = named(paragraph, 'w:br').filter((br) =>
    ['page', 'column'].includes(attribute(br, 'w:type') ?? ''),
  );
  const gone = [
    ...old.slice(0, have.leading),
    ...old.slice(Math.max(have.leading, old.length - have.breaks.length)),
  ];
  const [start, end] = [settingsOf(paragraph)?.at[3] ?? paragraph.at[1], paragraph.at[2]];
  const breaks = (kinds: string[]) =>
    kinds
      .map((kind) => `<w:r><w:br w:type="${kind === 'pageBreak' ? 'page' : 'column'}"/></w:r>`)
      .join('');
  return replaced(whole, [
    {
      from: start,
      to: start,
      text: breaks(Array.from({ length: wanted.leading }, () => 'pageBreak')),
    },
    ...gone.map((br) => over(br, '')),
    { from: end, to: end, text: breaks(wanted.breaks) },
  ]);
}

/** One tag, for an empty paragraph, has no place for anything in it. */
const opened = (paragraph: string) =>
  paragraph.endsWith('/>') ? `${paragraph.slice(0, -2)}></w:p>` : paragraph;

function first(paragraph: Element, xml: string, text: string): Text {
  const whole = opened(markup(xml, paragraph));
  const start = whole.indexOf('>') + 1;
  const tag = paragraph.at[1] === paragraph.at[3];
  return tag
    ? over(paragraph, whole.slice(0, start) + text + whole.slice(start))
    : { from: paragraph.at[1], to: paragraph.at[1], text };
}

const settingsOf = (paragraph: Element) => elements(paragraph).find(({ name }) => name === 'w:pPr');
const settings = (paragraph?: Paragraph) =>
  JSON.stringify(paragraph?.properties, (name, value) =>
    name.startsWith('_') || name === 'bookmarks' ? undefined : value,
  );
const key = ({ place }: Paragraph) => `${place?.part} ${place?.ordinal}`;
const names = (all: Element[]) => all.map(({ name }) => name).join();
const isCell = ({ name }: Element) => name === 'w:tc';

type Part = { text: string; root: Element };

/** Changes each saved part by its paragraphs, which `places` gets with the same ones of the edited document. Nothing
 *  when the two do not have the same number, which the last comparison reports. */
function broughtTogether(
  { live, saved, parts }: Versions,
  places: (
    xml: Part,
    pairs: (Omit<Pair, 'before'> & { before?: number })[],
    name: string,
  ) => Text[],
): Parts {
  if (live.paragraphs.length !== saved.paragraphs.length) return parts;
  const pairs = new Map<string, (Omit<Pair, 'before'> & { before?: number })[]>();
  for (const [index, now] of saved.paragraphs.entries()) {
    if (!now.place) continue;
    const { part, ordinal: after } = now.place;
    const one = live.paragraphs[index]!;
    if (!pairs.has(part)) pairs.set(part, []);
    pairs
      .get(part)!
      .push({
        before: one.place?.part === part ? one.place.ordinal : undefined,
        after,
        live: one,
        now,
      });
  }
  return changed(parts, (text, name) => {
    const root = pairs.has(name) && parse(text);
    return root ? replaced(text, places({ text, root }, pairs.get(name)!, name)) : text;
  });
}

/** The same for the paragraphs that are also in the original. */
function paired(
  versions: Versions,
  places: (source: Part, xml: Part, pairs: Pair[], name: string) => Text[],
): Parts {
  return broughtTogether(versions, (xml, pairs, name) => {
    const text = decoder.decode(versions.source[name]);
    const root = parse(text);
    const both = pairs.flatMap(({ before, ...rest }) =>
      before === undefined ? [] : [{ before, ...rest }],
    );
    return root ? places({ text, root }, xml, both, name) : [];
  });
}

/** All paragraphs in the order of the part, each with the tables, rows, cells and blocks it stands in. */
function withContainers(root: Element): { paragraph: Element; containers: Element[] }[] {
  const found: { paragraph: Element; containers: Element[] }[] = [];
  const visit = (element: Element, containers: Element[]) => {
    for (const child of elements(element)) {
      if (child.name === 'w:p') found.push({ paragraph: child, containers });
      visit(child, CONTAINERS.has(child.name) ? [...containers, child] : containers);
    }
  };
  visit(root, []);
  return found;
}

/** The same parts when `change` leaves every one as it is. */
function changed(parts: Parts, change: (xml: string, name: string) => string): Parts {
  const now = Object.entries(parts).flatMap(([name, bytes]): [string, Uint8Array][] => {
    if (!name.startsWith('word/') || !name.endsWith('.xml')) return [];
    const xml = decoder.decode(bytes);
    const other = change(xml, name);
    return other === xml ? [] : [[name, encoder.encode(other)]];
  });
  return now.length > 0 ? { ...parts, ...Object.fromEntries(now) } : parts;
}

/** The outermost pictures of a paragraph. */
function pictures(paragraph?: Element): Element[] {
  if (!paragraph) return [];
  return elements(paragraph).flatMap((child) =>
    PICTURES.has(child.name) ? [child] : pictures(child),
  );
}
