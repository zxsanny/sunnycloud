// The elements of a part, for comparing what two parts say and not how they are written.

export interface Element {
  name: string;
  /** Sorted by name. */
  attributes: [string, string][];
  content: (Element | string)[];
  /** Where it stands in the text of the part: its start, the end of its first tag, the start of its last, its end. */
  at: [number, number, number, number];
}

const TAG =
  /<!--[^]*?-->|<\?[^]*?\?>|<!\[CDATA\[[^]*?\]\]>|<(\/?)([^\s/>!?]+)((?:"[^"]*"|'[^']*'|[^"'<>])*?)(\/?)>/g;
const ATTRIBUTE = /([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
const ENTITIES: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };

/** The root element, or `null` when the tags do not match each other. */
export function parse(xml: string): Element | null {
  const top: Element = { name: '', attributes: [], content: [], at: [0, 0, 0, 0] };
  const path = [top];
  let at = 0;
  for (const tag of xml.matchAll(TAG)) {
    const [whole, closing, name, attributes, empty] = tag;
    const parent = path.at(-1)!;
    if (tag.index > at) parent.content.push(text(xml.slice(at, tag.index)));
    at = tag.index + whole.length;
    if (name === undefined) {
      if (whole.startsWith('<![CDATA[')) parent.content.push(whole.slice(9, -3));
      continue;
    }
    if (closing) {
      if (path.length === 1 || parent.name !== name) return null;
      parent.at[2] = tag.index;
      parent.at[3] = at;
      path.pop();
      continue;
    }
    const element: Element = {
      name,
      attributes: read(attributes!),
      content: [],
      at: [tag.index, at, at, at],
    };
    parent.content.push(element);
    if (!empty) path.push(element);
  }
  const [root, ...others] = elements(top);
  return path.length === 1 && root && others.length === 0 ? root : null;
}

export const elements = (element: Element) =>
  element.content.filter((child): child is Element => typeof child !== 'string');

function read(attributes: string): [string, string][] {
  const found = [...attributes.matchAll(ATTRIBUTE)];
  return found
    .map(([, name, double, single]): [string, string] => [name!, text(double ?? single ?? '')])
    .sort(([a], [b]) => (a < b ? -1 : 1));
}

const text = (written: string) =>
  written.replace(/&(?:#x([0-9a-fA-F]+)|#(\d+)|(\w+));/g, (whole, hex, decimal, name) => {
    if (name) return ENTITIES[name] ?? whole;
    return String.fromCodePoint(hex ? parseInt(hex, 16) : Number(decimal));
  });

/** The part with other text in the given places, which must not overlap. Texts for one place keep their order. */
export function replaced(
  xml: string,
  places: { from: number; to: number; text: string }[],
): string {
  const pieces: string[] = [];
  let at = 0;
  for (const { from, to, text } of places.toSorted((a, b) => a.from - b.from || a.to - b.to)) {
    pieces.push(xml.slice(at, from), text);
    at = to;
  }
  return places.length > 0 ? [...pieces, xml.slice(at)].join('') : xml;
}

/** Every element of that name, the inner ones too, in the order of the part. */
export function named(element: Element, name: string, found: Element[] = []): Element[] {
  for (const child of elements(element)) {
    if (child.name === name) found.push(child);
    named(child, name, found);
  }
  return found;
}

export const attribute = (element: Element, name: string) =>
  element.attributes.find(([key]) => key === name)?.[1];
