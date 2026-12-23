import type { DisplayListRect } from '@betteroffice/docx/layout/render';
import type { YrsLoc, YrsSelection } from '@betteroffice/docx/yrs';
import type { LivePerson } from '../connection.svelte';
import { decodeCursor, encodeCursor } from './cursors';
import type { WordDocument } from './document';
import type { Edits, Shape } from './edits';
import { Painter, Sheet } from './pages';
import { lineOf, rangeOf, samePlace, startOf, endOf, step, wordAt } from './places';

/** A rectangle on the stack of pages, in CSS pixels. */
export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** A page on the screen, or near it. */
export interface Paper extends Box {
  index: number;
  id: bigint;
}

export interface Other {
  person: number;
  name: string;
  caret: Box | null;
  picked: Box[];
}

const GAP = 16;
const EDGE = 24;
/** Smaller letters cannot be read: a narrow screen scrolls sideways instead. */
const LEAST_SCALE = 0.6;
/** The fonts of new text are looked for when nobody has typed for so long. */
const FONTS_MS = 400;

export type Move =
  | 'left'
  | 'right'
  | 'wordLeft'
  | 'wordRight'
  | 'up'
  | 'down'
  | 'pageUp'
  | 'pageDown'
  | 'lineStart'
  | 'lineEnd'
  | 'start'
  | 'end';

/**
 * A document on the screen: which pages are to be seen and where the cursors are on them. After every change, of this
 * person or of another, it all is worked out anew in the next frame.
 */
export class WordView {
  papers = $state.raw<Paper[]>([]);
  size = $state.raw({ width: 0, height: 0 });
  caret = $state.raw<Box | null>(null);
  picked = $state.raw<Box[]>([]);
  others = $state.raw<Other[]>([]);
  shape = $state.raw<Shape | null>(null);
  editable = $state(false);
  /** The engine cannot show the document as it is now. */
  broken = $state(false);
  /** After each time the document was drawn. */
  drawn = $state(0);

  /** Takes the keys back after a button was used. */
  focus: () => void = () => undefined;
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- read when the document is drawn, not by the page
  private people: ReadonlyMap<number, LivePerson> = new Map();
  private readonly painter: Painter;
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- not for the page either
  private readonly sheets = new Map<bigint, Sheet>();
  private boxes: Paper[] = [];
  private scale = 1;
  /** The text is another one than on the pages. */
  private stale = true;
  private following = false;
  private frame = 0;
  private fontTimer: ReturnType<typeof setTimeout> | undefined;
  private goalX: number | undefined;
  private cursor = '';
  private closed = false;

  constructor(
    readonly word: WordDocument,
    private readonly scroller: HTMLElement,
    private readonly moveCursor: (cursor: Uint8Array) => void,
  ) {
    this.painter = new Painter(word.session);
    word.onchange = () => this.textChanged();
    this.draw();
    // The stack has its size after this.
    requestAnimationFrame(() => {
      // On a narrow screen the text begins at its edge, not the paper.
      scroller.scrollLeft = (this.caret?.x ?? 0) - 12;
    });
    void this.findFonts();
  }

  destroy() {
    this.closed = true;
    this.word.onchange = () => undefined;
    cancelAnimationFrame(this.frame);
    clearTimeout(this.fontTimer);
  }

  showPeople(people: ReadonlyMap<number, LivePerson>) {
    this.people = people;
    this.redraw();
  }

  /** Something this person does to the text. The cursor comes into view after it. */
  edit<T>(act: (edits: Edits) => T): T | undefined {
    if (!this.editable) return undefined;
    this.goalX = undefined;
    this.follow();
    try {
      return act(this.word.edits);
    } catch (cause) {
      // The engine takes an edit whole or not at all.
      console.error('The engine refused an edit.', cause);
      return undefined;
    }
  }

  select(anchor: YrsLoc, head: YrsLoc = anchor) {
    this.goalX = undefined;
    this.word.edits.select(anchor, head);
    this.follow();
  }

  selectAll() {
    this.word.edits.selectAll();
    this.redraw();
  }

  /** The cursor keys. With `extend` the other end of the selection stays. */
  move(move: Move, extend: boolean) {
    const selection = this.word.selection;
    if (!selection) return;
    const { anchor, head } = selection;
    let to: YrsLoc | null;
    if (!extend && !samePlace(anchor, head) && (move === 'left' || move === 'right')) {
      const range = rangeOf(this.word.session, anchor, head);
      to = move === 'left' ? startOf(range) : endOf(range);
    } else {
      to = this.target(head, move);
    }
    // A selection stays in one cell, or in the text between the tables.
    if (!to || (extend && to.story !== anchor.story)) return this.follow();
    const goal = this.goalX;
    this.select(extend ? anchor : to, to);
    if (move === 'up' || move === 'down' || move === 'pageUp' || move === 'pageDown') {
      this.goalX = goal;
    }
  }

  /** The place under a point of the window; null beside the text that can be edited. */
  placeAt(clientX: number, clientY: number): YrsLoc | null {
    const origin = this.scroller.getBoundingClientRect();
    return this.placeOn(
      clientX - origin.left + this.scroller.scrollLeft,
      clientY - origin.top + this.scroller.scrollTop,
    );
  }

  /** Selects around a place: 2 for its word, 3 for its paragraph. */
  selectAround(at: YrsLoc, clicks: number) {
    const line = lineOf(this.word.session, at);
    const [from, to] = clicks === 2 ? wordAt(line, at.offset) : [0, line.length];
    this.select({ ...at, offset: from }, { ...at, offset: to });
  }

  /** The element of a page; pictures of it go in. */
  hold(paper: Paper, host: HTMLElement): () => void {
    const sheet = new Sheet(host, this.painter);
    this.sheets.set(paper.id, sheet);
    this.paint(paper);
    return () => {
      if (this.sheets.get(paper.id) === sheet) this.sheets.delete(paper.id);
    };
  }

  /** Another part of the document is on the screen, or the screen has another size. */
  readonly redraw = () => {
    this.frame ||= requestAnimationFrame(() => {
      this.frame = 0;
      this.draw();
    });
  };

  private follow() {
    this.following = true;
    this.redraw();
  }

  private textChanged() {
    this.stale = true;
    clearTimeout(this.fontTimer);
    this.fontTimer = setTimeout(() => void this.findFonts(), FONTS_MS);
    this.redraw();
  }

  private async findFonts() {
    try {
      if (!(await this.word.layout.findFonts()) || this.closed) return;
      this.stale = true;
      this.redraw();
    } catch (cause) {
      if (!this.closed) console.error('The fonts of the new text were not loaded.', cause);
    }
  }

  private draw() {
    try {
      if (this.stale) {
        const [first, last] = this.near();
        this.word.layout.update(first, last);
        this.stale = false;
      }
      this.measure();
      if (this.following) this.scrollToCaret();
      this.showPapers();
      this.placeCursors();
      this.shape = this.word.edits.shape();
      this.tellCursor();
      this.drawn += 1;
    } catch (cause) {
      console.error('The document cannot be shown.', cause);
      this.broken = true;
    }
  }

  /** Where the pages are, one under the other. */
  private measure() {
    const { pages } = this.word.layout;
    const widest = Math.max(1, ...pages.map(({ page }) => page.width));
    const room = this.scroller.clientWidth;
    const edge = room < 640 ? 8 : EDGE;
    const fits = (room - 2 * edge) / (pages[0]?.page.width ?? widest);
    this.scale = room > 0 ? Math.min(1, Math.max(LEAST_SCALE, fits)) : 1;
    const width = Math.max(room, widest * this.scale);
    let y = edge;
    this.boxes = pages.map(({ page, pageId }, index) => {
      const [w, h] = [page.width * this.scale, page.height * this.scale];
      const box = { index, id: pageId, x: Math.round((width - w) / 2), y, width: w, height: h };
      y += h + GAP;
      return box;
    });
    this.size = { width, height: y - GAP + edge };
  }

  /** The pages on the screen and one more on either side. */
  private near(): [first: number, last: number] {
    const { scrollTop, clientHeight } = this.scroller;
    if (this.boxes.length === 0) return [0, 1];
    const first = this.boxes.findIndex((box) => box.y + box.height > scrollTop);
    const last = this.boxes.findLastIndex((box) => box.y < scrollTop + clientHeight);
    return [Math.max(0, first - 1), Math.min(this.boxes.length - 1, Math.max(first, last) + 1)];
  }

  private showPapers() {
    const [first, last] = this.near();
    const papers = this.boxes.slice(first, last + 1);
    this.word.layout.build(papers.map(({ index }) => index));
    this.papers = papers;
    for (const paper of papers) this.paint(paper);
  }

  private paint({ id, index }: Paper) {
    const page = this.word.layout.page(index);
    if (page) this.sheets.get(id)?.show(page, this.scale);
  }

  private placeCursors() {
    const { selection } = this.word;
    this.caret = selection && this.caretOf(selection.head);
    this.picked = selection ? this.boxesOf(selection) : [];
    this.others = [...this.people].flatMap(([person, { name, cursor }]) => {
      const at = cursor && decodeCursor(this.word.session, cursor);
      return at ? [{ person, name, caret: this.caretOf(at.head), picked: this.boxesOf(at) }] : [];
    });
  }

  private tellCursor() {
    const cursor = encodeCursor(this.word.session);
    const text = String(cursor);
    if (!cursor || text === this.cursor) return;
    this.cursor = text;
    this.moveCursor(cursor);
  }

  private caretOf(at: YrsLoc): Box | null {
    const position = this.word.positionOf(at);
    if (position === null) return null;
    const rect = this.word.layout.where?.caretRect(position);
    return rect ? { ...this.boxOf(rect), width: 2 } : null;
  }

  private boxesOf({ anchor, head }: YrsSelection): Box[] {
    if (anchor.story !== head.story || samePlace(anchor, head)) return [];
    const { where } = this.word.layout;
    const ends = [this.word.positionOf(anchor), this.word.positionOf(head)];
    const [a, b] = ends as [number | null, number | null];
    if (!where || a === null || b === null) return [];
    const [from, to] = [Math.min(a, b), Math.max(a, b)];
    const [first, last] = [this.papers[0]?.index ?? 0, this.papers.at(-1)?.index ?? 0];
    const rects = where.rangeRectsOnPages?.(from, to, first, last) ?? where.rangeRects(from, to);
    return rects.map((rect) => this.boxOf(rect));
  }

  private boxOf({ pageIndex, x, y, width, height }: DisplayListRect): Box {
    const page = this.boxes[pageIndex] ?? { x: 0, y: 0 };
    const { scale } = this;
    return {
      x: page.x + x * scale,
      y: page.y + y * scale,
      width: width * scale,
      height: height * scale,
    };
  }

  /** Builds the page of a place, which may be far from the screen. */
  private pageOf(position: number): number | null {
    const { layout } = this.word;
    const far = layout.pages.findIndex(({ page: { positionSpan } }) =>
      positionSpan ? positionSpan[0] <= position && position <= positionSpan[1] : false,
    );
    if (far >= 0) layout.build([far]);
    return layout.where?.caretRect(position)?.pageIndex ?? null;
  }

  private scrollToCaret() {
    this.following = false;
    const head = this.word.selection?.head;
    const position = head && this.word.positionOf(head);
    if (!head || position == null || this.pageOf(position) === null) return;
    const caret = this.caretOf(head);
    if (!caret) return;
    const { scroller } = this;
    const room = Math.min(48, scroller.clientHeight / 4);
    if (
      caret.x < scroller.scrollLeft + 8 ||
      caret.x > scroller.scrollLeft + scroller.clientWidth - 8
    ) {
      scroller.scrollLeft = caret.x - scroller.clientWidth / 2;
    }
    if (caret.y < scroller.scrollTop + room) scroller.scrollTop = caret.y - room;
    else if (caret.y + caret.height > scroller.scrollTop + scroller.clientHeight - room) {
      scroller.scrollTop = caret.y + caret.height + room - scroller.clientHeight;
    }
  }

  private placeOn(x: number, y: number): YrsLoc | null {
    const { layout } = this.word;
    const box = this.boxes.find((page) => y < page.y + page.height + GAP / 2) ?? this.boxes.at(-1);
    if (!box) return null;
    layout.build([box.index]);
    const within = (value: number, most: number) => Math.max(1, Math.min(value, most - 1));
    const hit = layout.where?.hitTestRegions(
      box.index,
      within(x - box.x, box.width) / this.scale,
      within(y - box.y, box.height) / this.scale,
    );
    // Headers, footers and notes are shown, not edited.
    return hit?.region === 'body' && hit.pos !== null ? this.word.placeAt(hit.pos) : null;
  }

  private target(head: YrsLoc, move: Move): YrsLoc | null {
    const { session } = this.word;
    switch (move) {
      case 'left':
      case 'right':
      case 'wordLeft':
      case 'wordRight': {
        const way = move === 'left' || move === 'wordLeft' ? -1 : 1;
        const by = move === 'left' || move === 'right' ? 'character' : 'word';
        const offset = step(lineOf(session, head), head.offset, way, by);
        return offset === null ? this.word.beside(head, way) : { ...head, offset };
      }
      case 'up':
      case 'down':
        return this.vertical(head, move);
      case 'pageUp':
      case 'pageDown': {
        const caret = this.caretOf(head);
        if (!caret) return null;
        const by = this.scroller.clientHeight * 0.85 * (move === 'pageUp' ? -1 : 1);
        this.scroller.scrollTop += by;
        const y = caret.y + caret.height / 2 + by;
        if (y < 0) return this.target(head, 'start');
        if (y > this.size.height) return this.target(head, 'end');
        // Between two pages there is no text; the lines nearby are.
        return this.placeOn(caret.x, y) ?? this.placeOn(caret.x, y - by / 4);
      }
      case 'lineStart':
      case 'lineEnd': {
        const position = this.word.positionOf(head);
        if (position === null || this.pageOf(position) === null) return null;
        const line = this.word.layout.where?.visualLineAtPosition(position);
        const to = line && this.word.placeAt(move === 'lineStart' ? line.from : line.to);
        return to?.paraId === head.paraId ? to : null;
      }
      case 'start':
      case 'end': {
        const all = session.paragraphSpans('body');
        const paragraph = move === 'start' ? all[0] : all.at(-1);
        if (!paragraph) return null;
        const offset = move === 'start' ? 0 : paragraph.length;
        return { story: 'body', paraId: paragraph.paraId, offset };
      }
    }
  }

  private vertical(head: YrsLoc, direction: 'up' | 'down'): YrsLoc | null {
    const { layout } = this.word;
    const position = this.word.positionOf(head);
    const page = position === null ? null : this.pageOf(position);
    if (position === null || page === null) return null;
    layout.build([page - 1, page + 1].filter((index) => layout.pages[index]));
    const to = layout.where?.verticalMove(position, direction, this.goalX);
    if (!to) return null;
    this.goalX = to.goalX;
    return this.word.placeAt(to.position);
  }
}
