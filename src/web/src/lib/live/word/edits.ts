import {
  applyListToggle,
  tableBoundaryDeleteTarget,
  toggleAcross,
  type YrsInlineFormatDelta,
  type YrsLoc,
  type YrsSelectionContext,
  type YrsSession,
  type YrsStoryRange,
} from '@betteroffice/docx/yrs';
import type { Document } from '@betteroffice/docx/types/document';
import { clean, endOf, lineOf, rangeOf, samePlace, startOf, step, type Step } from './places';

export type Mark = 'bold' | 'italic' | 'underline';
export type Alignment = 'left' | 'center' | 'right' | 'both';
export type ListKind = 'bullet' | 'numbered';

/** Why something was not done, for the person who asked for it. */
export type Declined = 'LinkNeedsText' | 'LinkNeedsPlainText';

/** What the buttons show of the selection. */
export interface Shape {
  marks: Record<Mark, boolean>;
  style: string | null;
  alignment: Alignment;
  list: ListKind | null;
  link: string | null;
}

/**
 * What a person does to the document, at the engine's selection, which moves along with everybody's edits. Only edits
 * that a save can write are here (`src/word/README.md`, "Known refusals").
 */
export class Edits {
  /** For the next text typed at the cursor. */
  private pending: YrsInlineFormatDelta | null = null;

  constructor(
    private readonly session: YrsSession,
    private readonly document: Document,
  ) {}

  /** The selected text; empty at a cursor. Null while nothing was selected yet. */
  range(): YrsStoryRange | null {
    const selection = this.session.selection();
    return selection && rangeOf(this.session, selection.anchor, selection.head);
  }

  select(anchor: YrsLoc, head: YrsLoc = anchor) {
    this.pending = null;
    this.session.setSelection(anchor, head);
  }

  insert(text: string) {
    const lines = clean(text).split('\n');
    let at = this.emptied();
    if (!at) return;
    for (const [index, line] of lines.entries()) {
      if (index > 0) at = this.split(at);
      if (line === '') continue;
      const { range } = this.session.insertText(at, line);
      const end: YrsLoc = range ? endOf(range) : { ...at, offset: at.offset + line.length };
      if (this.pending) {
        const { story, paraId, offset } = at;
        const typed = { story, start: { paraId, offset }, end: { paraId, offset: end.offset } };
        this.session.formatRange(typed, this.pending);
      }
      at = end;
    }
    this.select(at);
  }

  /** What a keyboard, a spelling menu or a voice made of a paragraph's text: `from` to `to` became `text`. */
  replace(at: YrsLoc, from: number, to: number, text: string) {
    const range = this.range();
    const isHere =
      range !== null &&
      range.start.paraId === at.paraId &&
      range.end.paraId === at.paraId &&
      range.start.offset === from &&
      range.end.offset === to;
    if (!isHere) this.select({ ...at, offset: from }, { ...at, offset: to });
    if (text === '') this.emptied();
    else this.insert(text);
  }

  /** Enter. After a heading comes the style that the heading names as the next one. */
  newParagraph() {
    const at = this.emptied();
    if (!at) return;
    const atEnd = at.offset === lineOf(this.session, at).length;
    const style = this.styleAt(at);
    const next = this.split(at);
    const follower = atEnd ? this.styleOf(style)?.next : undefined;
    if (follower && follower !== style) this.restyle(caretRange(next), follower);
    this.select(next);
  }

  newLine() {
    const at = this.emptied();
    if (!at) return;
    const { range } = this.session.insertLineBreak(at);
    this.select(range ? endOf(range) : { ...at, offset: at.offset + 1 });
  }

  /** Backspace and Delete, by a character or a word. */
  remove(way: -1 | 1, by: Step) {
    const selection = this.session.selection();
    if (!selection) return;
    if (!samePlace(selection.anchor, selection.head)) {
      this.emptied();
      return;
    }
    const { session } = this;
    const at = selection.head;
    const intoTable = tableBoundaryDeleteTarget(
      {
        paragraphSpans: (story) => session.paragraphSpans(story),
        paragraphSegments: (story, units) => session.storySegmentUnits(story, units),
      },
      at,
      way < 0 ? 'backward' : 'forward',
    );
    if (intoTable) return this.select(intoTable);
    const to = step(lineOf(session, at), at.offset, way, by);
    if (to !== null) {
      const range = rangeOf(session, at, { ...at, offset: to });
      session.deleteRange(range);
      return this.select(startOf(range));
    }
    if (way < 0 && this.leaveList(at)) return;
    this.join(at, way);
  }

  /** The end of one paragraph goes, so that two become one. */
  private join(at: YrsLoc, way: -1 | 1) {
    const paragraphs = this.session.paragraphSpans(at.story);
    const index = paragraphs.findIndex(({ paraId }) => paraId === at.paraId);
    const first = paragraphs[way < 0 ? index - 1 : index];
    const second = paragraphs[way < 0 ? index : index + 1];
    if (!first || !second) return;
    this.session.mergeParagraphs(at.story, first.paraId);
    this.select({ story: at.story, paraId: first.paraId, offset: first.length });
  }

  /** Backspace before the first character of a list item takes the bullet first. */
  private leaveList(at: YrsLoc): boolean {
    const list = this.listAt(this.session.selectionContext(caretRange(at)));
    if (!list) return false;
    applyListToggle(this.session, caretRange(at), list);
    this.select(at);
    return true;
  }

  toggle(mark: Mark) {
    const range = this.range();
    if (!range) return;
    if (isEmpty(range)) {
      const on = this.pending?.[mark] ?? this.session.selectionContext(range)[mark] === true;
      this.pending = { ...this.pending, [mark]: !on };
      return;
    }
    toggleAcross(this.session, [range], mark);
  }

  setStyle(styleId: string) {
    const range = this.range();
    if (range) this.restyle(range, styleId);
  }

  /** A paragraph keeps the alignment of its old style in the shared state, so the new one is set with it. */
  private restyle(range: YrsStoryRange, styleId: string) {
    this.session.applyParagraphStyle(range, styleId);
    const alignment = this.styleOf(styleId)?.pPr?.alignment ?? 'left';
    const now = this.session.selectionContext(range).alignment ?? 'left';
    if (now !== alignment) this.align(alignment as Alignment, range);
  }

  align(alignment: Alignment, range = this.range()) {
    if (range) this.session.setParagraphAttrs(range, { alignment });
  }

  toggleList(kind: ListKind) {
    const range = this.range();
    if (range) applyListToggle(this.session, range, kind);
  }

  /** Null takes the link away. */
  link(href: string | null): Declined | null {
    let range = this.range();
    if (!range) return null;
    if (isEmpty(range)) range = this.linkAround(startOf(range));
    if (!range) return 'LinkNeedsText';
    if (href !== null && !this.isPlain(range)) return 'LinkNeedsPlainText';
    this.session.setHyperlink(range, href === null ? null : { href });
    return null;
  }

  shape(): Shape | null {
    const range = this.range();
    if (!range) return null;
    const context = this.session.selectionContext(range);
    const on = (mark: Mark) => Boolean(this.pending?.[mark] ?? context[mark] === true);
    return {
      marks: { bold: on('bold'), italic: on('italic'), underline: on('underline') },
      style: context.styleId ?? this.defaultStyle(),
      alignment: alignmentOf(context.alignment),
      list: this.listAt(context),
      link: this.linkAt(startOf(range), isEmpty(range)),
    };
  }

  /** The address of the link that a place is in. */
  linkUnder(at: YrsLoc): string | null {
    return this.linkAt(at, false);
  }

  text(): string {
    const range = this.range();
    return range && !isEmpty(range) ? textOf(this.session, range) : '';
  }

  selectAll() {
    const story = this.session.selection()?.head.story ?? 'body';
    const all = this.session.paragraphSpans(story);
    const [first, last] = [all[0], all.at(-1)];
    if (!first || !last) return;
    this.select(
      { story, paraId: first.paraId, offset: 0 },
      { story, paraId: last.paraId, offset: last.length },
    );
  }

  undo(): boolean {
    this.pending = null;
    return this.session.undo();
  }

  redo(): boolean {
    this.pending = null;
    return this.session.redo();
  }

  /** The place where new text goes, after what was selected is gone. */
  private emptied(): YrsLoc | null {
    const range = this.range();
    if (!range) return null;
    if (isEmpty(range)) return startOf(range);
    const left = this.session.deleteRange(range).range;
    const at = startOf(left ?? range);
    const { pending } = this;
    this.select(at);
    this.pending = pending;
    return at;
  }

  private split(at: YrsLoc): YrsLoc {
    return { story: at.story, paraId: this.session.splitParagraph(at).secondParaId, offset: 0 };
  }

  private styleAt(at: YrsLoc): string | null {
    return this.session.selectionContext(caretRange(at)).styleId;
  }

  private styleOf(id: string | null) {
    return this.document.package.styles?.styles.find((style) => style.styleId === id);
  }

  private defaultStyle(): string | null {
    const styles = this.document.package.styles?.styles ?? [];
    return styles.find((style) => style.type === 'paragraph' && style.default)?.styleId ?? null;
  }

  private listAt({ paragraphProperties }: YrsSelectionContext): ListKind | null {
    if (!paragraphProperties.numPr?.numId) return null;
    return paragraphProperties.listIsBullet ? 'bullet' : 'numbered';
  }

  /** What a paragraph is made of. */
  private pieces({ story, paraId }: Pick<YrsLoc, 'story' | 'paraId'>) {
    let at = 0;
    return (this.session.paragraphSegments(story, paraId) ?? []).flatMap((part) => {
      if (part.kind === 'pilcrow') return [];
      const from = at;
      at += part.kind === 'text' ? part.text.length : 1;
      return [{ from, to: at, isText: part.kind === 'text', attributes: part.attributes }];
    });
  }

  private linkAt(at: YrsLoc, before: boolean): string | null {
    const under = this.pieces(at).find(({ from, to }) =>
      before ? from < at.offset && at.offset <= to : from <= at.offset && at.offset < to,
    );
    return under ? hrefOf(under.attributes) : null;
  }

  private linkAround(at: YrsLoc): YrsStoryRange | null {
    const href = this.linkAt(at, true);
    if (href === null) return null;
    const pieces = this.pieces(at);
    const touching = pieces.findIndex(({ from, to }) => from < at.offset && at.offset <= to);
    let [first, last] = [touching, touching];
    const same = (index: number) => {
      const piece = pieces[index];
      return piece !== undefined && hrefOf(piece.attributes) === href;
    };
    while (same(first - 1)) first -= 1;
    while (same(last + 1)) last += 1;
    const [from, to] = [pieces[first]?.from ?? 0, pieces[last]?.to ?? 0];
    const { story, paraId } = at;
    return { story, start: { paraId, offset: from }, end: { paraId, offset: to } };
  }

  /** The engine writes no address for a link over a suggested change, nor for one around a control in the line. */
  private isPlain(range: YrsStoryRange): boolean {
    return paragraphsIn(this.session, range).every(({ paraId, from, to }) =>
      this.pieces({ story: range.story, paraId }).every(
        (piece) =>
          piece.to <= from ||
          piece.from >= to ||
          (piece.isText && !piece.attributes.ins && !piece.attributes.del),
      ),
    );
  }
}

const caretRange = ({ story, paraId, offset }: YrsLoc): YrsStoryRange => ({
  story,
  start: { paraId, offset },
  end: { paraId, offset },
});

const isEmpty = ({ start, end }: YrsStoryRange) =>
  start.paraId === end.paraId && start.offset === end.offset;

const alignmentOf = (alignment: string | null): Alignment =>
  alignment === 'center' || alignment === 'right' || alignment === 'both' ? alignment : 'left';

function hrefOf({ hyperlink }: Record<string, unknown>): string | null {
  const href = (hyperlink as { href?: unknown } | null | undefined)?.href;
  return typeof href === 'string' ? href : null;
}

function paragraphsIn(session: YrsSession, { story, start, end }: YrsStoryRange) {
  const all = session.paragraphSpans(story);
  const first = all.findIndex(({ paraId }) => paraId === start.paraId);
  const last = all.findIndex(({ paraId }) => paraId === end.paraId);
  return all.slice(first, last + 1).map(({ paraId, length }) => ({
    paraId,
    from: paraId === start.paraId ? start.offset : 0,
    to: paraId === end.paraId ? end.offset : length,
  }));
}

/** The words between two places, a line for each paragraph. */
export function textOf(session: YrsSession, range: YrsStoryRange): string {
  return paragraphsIn(session, range)
    .map(({ paraId, from, to }) =>
      lineOf(session, { story: range.story, paraId, offset: 0 })
        .slice(from, to)
        .replaceAll('\uFFFC', ''),
    )
    .join('\n');
}
