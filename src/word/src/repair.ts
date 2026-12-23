// What the engine leaves out, put back. It writes some parts anew as a whole, and then drops every detail it does not
// know; and when it writes an edited paragraph, it drops the page break after it and part of what a picture says.

import type { YrsSession } from '@betteroffice/docx/yrs';

import { paragraphs, type Paragraph } from './content.ts';
import type { Edited, Parts } from './untouched.ts';
import { attribute, elements, named, parse, replaced, type Element } from './xml.ts';

const PICTURES = ['mc:AlternateContent', 'w:drawing', 'w:pict', 'w:object'];
const CONTAINERS = new Set(['w:tbl', 'w:tr', 'w:tc', 'w:sdt']);
/** What those say about themselves. The editor has no tool that changes it. */
const SETTINGS = new Set(['w:tblPr', 'w:tblGrid', 'w:tblPrEx', 'w:trPr', 'w:tcPr', 'w:sdtPr', 'w:sdtEndPr']);
/** What a picture of the time before drawings says here. The engine keeps those as they are. */
const NOTHING = 'NaN,NaN';
/** One pixel, the unit of the engine, in the unit of the file. */
const PIXEL = 9525;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** The saved parts with the pictures as the original has them. The editor cannot change a picture, only delete it. */
export function withPictures(original: Parts, saved: Parts): Parts {
  return changed(saved, (xml, name) => {
    if (!original[name] || !PICTURES.some((picture) => xml.includes(`<${picture}`))) return xml;
    const source = decoder.decode(original[name]);
    const [from, to] = [pictures(source), pictures(xml)];
    const known = new Set(from.map(({ markup }) => markup));
    const kept = new Set(to.map(({ markup }) => markup));
    const missing = from.filter(({ markup, looks }) => !kept.has(markup) && looks !== NOTHING);
    const places = to.flatMap(({ markup, looks, at }) => {
      if (known.has(markup)) return [];
      const index = missing.findIndex((picture) => picture.looks === looks);
      if (index < 0) return [];
      const [picture] = missing.splice(index, 1);
      return [{ from: at[0], to: at[3], text: picture!.markup }];
    });
    return replaced(xml, places);
  });
}

/** The saved parts with every untouched paragraph as the original has it, and so the tables and blocks around it. */
export function withUntouched(edited: YrsSession, saved: YrsSession, original: Parts, parts: Parts, { paragraphs: touched }: Edited): Parts {
  const pairs = new Map<string, [number, number][]>();
  for (const [live, now] of matched(edited, saved)) {
    if (live && now && live.part === now.part) pairs.set(live.part, [...(pairs.get(live.part) ?? []), [live.ordinal, now.ordinal]]);
  }
  return changed(parts, (xml, name) => {
    const ordinals = pairs.get(name);
    const source = original[name] && decoder.decode(original[name]);
    const [from, to] = [source && parse(source), ordinals && parse(xml)];
    if (!source || !from || !to) return xml;
    const [old, now] = [withContainers(from), withContainers(to)];
    const markup = (element: Element) => source.slice(element.at[0], element.at[3]);
    const places = new Map<number, { from: number; to: number; text: string }>();
    const put = (element: Element, text: string) => places.set(element.at[0], { from: element.at[0], to: element.at[3], text });
    const live = new Set(ordinals!.map(([, after]) => now[after]?.paragraph));
    for (const [before, after] of ordinals!) {
      const [was, is] = [old[before], now[after]];
      if (!was || !is) continue;
      if (!touched.get(name)?.has(before)) put(is.paragraph, markup(was.paragraph));
      if (was.containers.map((one) => one.name).join() !== is.containers.map((one) => one.name).join()) continue;
      is.containers.forEach((container, depth) => {
        const [cells, own] = [container, was.containers[depth]!].map((one) => elements(one).filter(isCell)) as [Element[], Element[]];
        cells.forEach((cell, index) => {
          // A cell that another one covers is in no text; the editor does not know that it is there.
          const hidden = cells.length === own.length && !named(cell, 'w:p').some((paragraph) => live.has(paragraph));
          if (hidden) put(cell, markup(own[index]!));
        });
        for (const settings of elements(container).filter((child) => SETTINGS.has(child.name))) {
          const own = elements(was.containers[depth]!).find((child) => child.name === settings.name);
          if (own) put(settings, markup(own));
        }
      });
    }
    return replaced(xml, [...places.values()]);
  });
}

/** The saved parts with a page or column break wherever the edited document has one, and nowhere else. A paragraph
 *  whose break went to another one, as when it was split, joins the edited ones. */
export function withBreaks(session: YrsSession, saved: YrsSession, parts: Parts, edited: Edited): Parts {
  const wrong = new Map<string, { ordinal: number; wanted: Paragraph; have: Paragraph }[]>();
  for (const [before, now, wanted, have] of matched(session, saved)) {
    if (!now || (have.leading === wanted.leading && have.breaks.join() === wanted.breaks.join())) continue;
    if (before) edited.paragraphs.set(before.part, new Set(edited.paragraphs.get(before.part)).add(before.ordinal));
    wrong.set(now.part, [...(wrong.get(now.part) ?? []), { ordinal: now.ordinal, wanted, have }]);
  }
  return changed(parts, (xml, name) => {
    const root = wrong.has(name) && parse(xml);
    if (!root) return xml;
    const all = named(root, 'w:p');
    const places = wrong.get(name)!.map(({ ordinal, wanted, have }) => {
      const { at } = all[ordinal]!;
      return { from: at[0], to: at[3], text: rebroken(xml.slice(at[0], at[3]), wanted, have) };
    });
    return replaced(xml, places);
  });
}

/** The paragraph with other breaks before and after its text. */
function rebroken(xml: string, wanted: Paragraph, have: Paragraph): string {
  // One tag, for an empty paragraph, has no place for a break in it.
  const whole = xml.endsWith('/>') ? `${xml.slice(0, -2)}></w:p>` : xml;
  const paragraph = parse(whole)!;
  const old = named(paragraph, 'w:br').filter((br) => ['page', 'column'].includes(attribute(br, 'w:type') ?? ''));
  const gone = [...old.slice(0, have.leading), ...old.slice(Math.max(have.leading, old.length - have.breaks.length))];
  const [properties] = elements(paragraph).filter(({ name }) => name === 'w:pPr');
  const [start, end] = [properties?.at[3] ?? paragraph.at[1], paragraph.at[2]];
  const breaks = (kinds: string[]) =>
    kinds.map((kind) => `<w:r><w:br w:type="${kind === 'pageBreak' ? 'page' : 'column'}"/></w:r>`).join('');
  return replaced(whole, [
    { from: end, to: end, text: breaks(wanted.breaks) },
    ...gone.map(({ at }) => ({ from: at[0], to: at[3], text: '' })),
    { from: start, to: start, text: breaks(Array.from({ length: wanted.leading }, () => 'pageBreak')) },
  ]);
}

/** The part a paragraph stands in, and its place among all paragraphs there. */
export interface Place {
  part: string;
  ordinal: number;
}

/** Each paragraph of the edited document with the same one of the saved document, and where the two stand in the parts;
 *  none when the two do not have the same number, which the last comparison reports. */
function matched(edited: YrsSession, saved: YrsSession): [Place | undefined, Place | undefined, Paragraph, Paragraph][] {
  const [wanted, have] = [paragraphs(edited), paragraphs(saved)];
  if (wanted.length !== have.length) return [];
  const [before, after] = [placesOf(edited), placesOf(saved)];
  return wanted.map((one, index) => {
    const other = have[index]!;
    return [before.get(key(one)), after.get(key(other)), one, other];
  });
}

const isCell = ({ name }: Element) => name === 'w:tc';

const key = ({ story, paraId }: { story: string; paraId: string }) => `${story} ${paraId}`;

/** Where the file has the paragraphs of the session, by their story and id. */
export function placesOf(session: YrsSession): Map<string, Place> {
  // The cells of a deleted table are still in the session, but no text leads to them.
  const read = new Set(paragraphs(session).map(key));
  const known = session.paragraphIdentities().paragraphs;
  return new Map(
    known.flatMap(({ session: now, source }): [string, Place][] =>
      now && source && read.has(key(now)) ? [[key(now), { part: source.partUri.replace(/^\//, ''), ordinal: source.paragraphOrdinal }]] : [],
    ),
  );
}

/** All paragraphs in the order of the part, each with the tables, rows, cells and blocks it stands in. */
function withContainers(element: Element, containers: Element[] = []): { paragraph: Element; containers: Element[] }[] {
  return elements(element).flatMap((child) => {
    const inner = CONTAINERS.has(child.name) ? [...containers, child] : containers;
    return [...(child.name === 'w:p' ? [{ paragraph: child, containers }] : []), ...withContainers(child, inner)];
  });
}

/** The parts without the note where a page ended, which the engine writes in a place where no program expects it. */
export function withoutPageNotes(saved: Parts): Parts {
  return changed(saved, (xml) => xml.replaceAll('<w:lastRenderedPageBreak/><w:rPr>', '<w:rPr>'));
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

/** The outermost pictures of a part. Two look the same when they show the same file in the same size; a drawn shape,
 *  which shows no file, has to have the same name too. */
function pictures(xml: string): { markup: string; looks: string; at: Element['at'] }[] {
  const outermost = (element: Element): Element[] =>
    elements(element).flatMap((child) => (PICTURES.includes(child.name) ? [child] : outermost(child)));
  const root = parse(xml);
  return (root ? outermost(root) : []).map((picture) => {
    const files = [picture, ...all(picture)].flatMap(({ attributes }) =>
      attributes.filter(([name]) => name.startsWith('r:')).map(([, id]) => id),
    );
    const [extent] = named(picture, 'wp:extent');
    const size = ['cx', 'cy'].map((side) => Math.round(Number(extent && attribute(extent, side)) / PIXEL));
    const [shape] = named(picture, 'wp:docPr');
    const name = files.length === 0 && shape ? ['id', 'name'].map((one) => attribute(shape, one)) : [];
    return { markup: xml.slice(picture.at[0], picture.at[3]), looks: [...new Set(files), ...size, ...name].join(), at: picture.at };
  });
}

const all = (element: Element): Element[] => elements(element).flatMap((child) => [child, ...all(child)]);
