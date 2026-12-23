// What a reader sees in a document, for comparing the edited one with the saved one.

import type { YrsSession } from '@betteroffice/docx/yrs';

type Values = Record<string, unknown>;

export interface Paragraph {
  story: string;
  paraId: string;
  /** Text, with one `OBJECT` for everything that is not text. */
  text: string;
  spans: { length: number; looks: Values }[];
  /** What the paragraph says about itself that the editor can change. */
  properties: Values;
  /** How many page breaks stand before its text. */
  leading: number;
  /** The page and column breaks at its end. */
  breaks: string[];
}

const OBJECT = '\ufffc';
const PROPERTIES = ['pStyle', 'alignment', 'listIsBullet', 'pageBreakBefore'];
/** What makes an object the one it was. */
const IDENTITY = ['rId', 'width', 'height', 'fieldType', 'instruction', 'footnoteRefId', 'endnoteRefId', 'ommlXml', 'xml'];

/** The paragraphs of all stories, each table cell and block where it stands in the text around it. */
export function paragraphs(session: YrsSession): Paragraph[] {
  const found: Paragraph[] = [];
  const seen = new Set<string>();
  const visit = (story: string) => {
    if (seen.has(story)) return;
    seen.add(story);
    let last: Paragraph | undefined;
    let open = empty(story);
    let blocksOnly = true;
    for (const segment of session.storySegments(story)) {
      if (segment.kind === 'text') {
        add(open, segment.text, segment.attributes);
        blocksOnly = false;
      } else if (segment.kind === 'pilcrow') {
        const { paraId, properties } = segment;
        last = { ...open, paraId, properties, leading: open.leading + (properties.pageBreakBeforeRun ? 1 : 0) };
        found.push(last);
        open = empty(story);
        blocksOnly = true;
      } else {
        const kind = segment.embedKind;
        const payload = (segment.payload ?? {}) as Values;
        if (last && !open.text && (kind === 'pageBreak' || kind === 'columnBreak')) {
          last.breaks.push(kind);
          continue;
        }
        if (kind === 'pageBreak' && blocksOnly) {
          open.leading += 1;
          continue;
        }
        if (kind !== 'table' && kind !== 'blockSdt') blocksOnly = false;
        // The mark of a comment comes back when its text is deleted, for the comment is still there.
        if (payload.fieldType === 'COMMENT') continue;
        add(open, OBJECT, { kind, ...Object.fromEntries(IDENTITY.map((name) => [name, payload[name]])) });
        storiesIn(payload).forEach(visit);
      }
    }
    if (open.text) found.push(open);
  };
  ['body', ...session.storyIds().filter((story) => !story.startsWith('body'))].forEach(visit);
  return found;
}

/** Where the saved document does not say what the edited one says; `null` when it says all of it. */
export function difference(edited: Paragraph[], saved: Paragraph[]): string | null {
  if (edited.length !== saved.length) return 'the number of paragraphs';
  for (const [index, paragraph] of edited.entries()) {
    const what = differs(paragraph, saved[index]!);
    if (what) return `the ${what} of paragraph ${paragraph.paraId}`;
  }
  return null;
}

function differs(edited: Paragraph, saved: Paragraph): string | undefined {
  if (edited.text !== saved.text) return 'text';
  if (edited.leading !== saved.leading || edited.breaks.join() !== saved.breaks.join()) return 'page breaks';
  const property = PROPERTIES.find((name) => !sameProperty(name, edited.properties[name], saved.properties[name]));
  return property ?? (keepsLooks(edited, saved) ? undefined : 'look');
}

const empty = (story: string): Paragraph => ({ story, paraId: '', text: '', spans: [], properties: {}, leading: 0, breaks: [] });

/** An alignment the edited paragraph does not name is the one of its style, which the saved one may name. */
const sameProperty = (name: string, edited: unknown, saved: unknown) =>
  (edited || null) === (saved || null) || (name === 'alignment' && !edited);

function add(paragraph: Paragraph, text: string, looks: Values): void {
  paragraph.text += text;
  paragraph.spans.push({ length: text.length, looks });
}

function storiesIn(payload: Values): string[] {
  const rows = (payload.rows ?? []) as { cells?: { story?: string }[] }[];
  const cells = rows.flatMap((row) => row.cells ?? []);
  return [payload, ...cells].map(({ story }) => story).filter((story): story is string => typeof story === 'string');
}

/** The saved text may look more: what it took from its style is written out. It may not look less. */
function keepsLooks(edited: Paragraph, saved: Paragraph): boolean {
  let [index, left] = [0, saved.spans[0]?.length ?? 0];
  return edited.spans.every(({ length, looks }) => {
    for (let todo = length; todo > 0; ) {
      if (left === 0) left = saved.spans[++index]!.length;
      if (!includes(saved.spans[index]!.looks, looks)) return false;
      const step = Math.min(todo, left);
      todo -= step;
      left -= step;
    }
    return true;
  });
}

function includes(saved: Values, edited: Values): boolean {
  return Object.entries(edited).every(([name, value]) => {
    // The bold and italic of Arabic and Hebrew text, which go with those of all other text.
    if (name.startsWith('_') || name.endsWith('Cs')) return true;
    const other = saved[name];
    if (value === null || value === undefined || value === false) return !other;
    if (name === 'hyperlink') return target(value) === target(other);
    if (typeof value !== 'object') return value === other;
    return typeof other === 'object' && other !== null && includes(other as Values, value as Values);
  });
}

const target = (link: unknown) => {
  const { href, anchor } = (link ?? {}) as Values;
  return href || anchor;
};
