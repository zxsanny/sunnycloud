import { tick } from 'svelte';
import {
  coloursOn,
  colsOf,
  columnName,
  lineAt,
  paintCells,
  readSelection,
  rectOf,
  rowsOf,
  type Desk,
  type Frame,
  type Grid,
  type Palette,
} from '$lib/live/sheet';

/** Height of the letters above the sheet, and width of the numbers beside it. */
export const TOP = 24;
export const SIDE = 52;

/** The tokens the sheet is drawn in, and those that tell people apart (as in the text editor). */
const TOKENS = {
  paper: '--bg-raised',
  ink: '--text-primary',
  bar: '--bg-surface',
  barInk: '--text-secondary',
  barOn: '--action-subtle',
  barOnInk: '--on-action-subtle',
  line: '--border',
  lineStrong: '--border-strong',
  own: '--action',
  onPerson: '--on-action',
} as const;
const PEOPLE = [
  '--action-active',
  '--success',
  '--warning',
  '--danger',
  '--text-secondary',
  '--action',
];

type Colours = Record<keyof typeof TOKENS, string> & { people: string[]; cells: Palette };

/** The value of tokens as the theme of the page has them: only an element's colour is a plain one. */
function readColours(host: HTMLElement): Colours {
  const probe = document.createElement('span');
  host.append(probe);
  const read = (token: string) => {
    probe.style.color = `var(${token})`;
    return getComputedStyle(probe).color;
  };
  const named = Object.fromEntries(
    Object.entries(TOKENS).map(([name, token]) => [name, read(token)]),
  ) as Record<keyof typeof TOKENS, string>;
  const people = PEOPLE.map(read);
  probe.remove();
  const { paper, ink, line } = named;
  return { ...named, people, cells: { file: coloursOn(paper, ink), paper, gridline: line } };
}

/** The sheet on its canvas: asks the engine for the part that is seen and draws it, one frame at a time. */
export class SheetView {
  /** What is drawn. */
  grid = $state.raw<Grid | null>(null);
  extent = $state.raw({ width: 0, height: 0 });
  /** A line while a row or column is made larger: where it will end. */
  guide = $state.raw<{ axis: 'rows' | 'cols'; at: number } | null>(null);

  private frame: Frame | null = null;
  private colours: Colours;
  private readonly ctx: CanvasRenderingContext2D | null;
  // Not state: a picture that has come is drawn by `repaint`.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private readonly pictures = new Map<string, ImageBitmap | null>();
  private asking = false;
  private stale = false;
  private painting = 0;
  private closed = false;
  private readonly undo: (() => void)[] = [];

  constructor(
    private readonly desk: Desk,
    private readonly scroller: HTMLElement,
    private readonly canvas: HTMLCanvasElement,
  ) {
    this.ctx = canvas.getContext('2d');
    this.colours = readColours(scroller);
    const themeChanged = () => {
      this.colours = readColours(scroller);
      this.repaint();
    };
    const dark = matchMedia('(prefers-color-scheme: dark)');
    dark.addEventListener('change', themeChanged);
    const chosen = new MutationObserver(themeChanged);
    chosen.observe(document.documentElement, { attributeFilter: ['data-theme'] });
    const resized = new ResizeObserver(() => this.refresh());
    resized.observe(scroller);
    this.undo.push(
      () => dark.removeEventListener('change', themeChanged),
      () => chosen.disconnect(),
      () => resized.disconnect(),
    );
    // A canvas does not wait for its fonts, and does not draw again when they have come.
    void document.fonts
      .load("15px 'Sheet Sans'", 'aя')
      .then(() => this.repaint())
      .catch((cause: unknown) => console.warn('The font of the sheet was not loaded.', cause));
  }

  close() {
    this.closed = true;
    cancelAnimationFrame(this.painting);
    for (const undo of this.undo) undo();
    for (const picture of this.pictures.values()) picture?.close();
  }

  /** The room for cells. */
  private get size() {
    const { clientWidth, clientHeight } = this.scroller;
    return { width: Math.max(1, clientWidth - SIDE), height: Math.max(1, clientHeight - TOP) };
  }

  /** Asks for what is seen now. While an answer is on its way only the last wish counts. */
  refresh() {
    if (this.asking) this.stale = true;
    else void this.ask();
  }

  private async ask() {
    this.asking = true;
    this.stale = false;
    const { width, height } = this.size;
    const { scrollLeft, scrollTop } = this.scroller;
    const { live, sheet } = this.desk;
    try {
      const answer = await live.ask('frame', sheet, scrollLeft, scrollTop, width, height);
      if (this.closed) return;
      const frame = JSON.parse(answer) as Frame;
      this.frame = frame;
      this.grid = frame.list.grid;
      if (frame.width !== this.extent.width || frame.height !== this.extent.height) {
        this.extent = { width: frame.width, height: frame.height };
      }
      this.repaint();
    } catch (cause) {
      // The sheet went a moment ago: the desk moves to another one and asks again.
      console.warn('The sheet could not be drawn.', cause);
    } finally {
      this.asking = false;
      if (this.stale && !this.closed) this.refresh();
    }
  }

  /** Draws the same cells again, with another selection or in other colours. */
  repaint() {
    cancelAnimationFrame(this.painting);
    this.painting = requestAnimationFrame(() => this.paint());
  }

  private paint() {
    const { ctx, frame, canvas, colours } = this;
    if (!ctx || !frame || this.closed) return;
    const { clientWidth, clientHeight } = this.scroller;
    const scale = devicePixelRatio;
    const [width, height] = [Math.round(clientWidth * scale), Math.round(clientHeight * scale)];
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
      canvas.style.width = `${clientWidth}px`;
      canvas.style.height = `${clientHeight}px`;
    }
    const { grid, commands } = frame.list;
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    ctx.fillStyle = colours.paper;
    ctx.fillRect(0, 0, clientWidth, clientHeight);
    ctx.save();
    ctx.translate(SIDE, TOP);
    ctx.beginPath();
    ctx.rect(0, 0, clientWidth - SIDE, clientHeight - TOP);
    ctx.clip();
    paintCells(ctx, commands, colours.cells, (id) => this.picture(id));
    this.paintDividers(ctx, grid);
    this.paintPeople(ctx, grid);
    this.paintSelection(ctx, grid);
    ctx.restore();
    this.paintBars(ctx, grid, clientWidth, clientHeight);
    if (this.guide) {
      ctx.fillStyle = colours.own;
      if (this.guide.axis === 'cols') ctx.fillRect(this.guide.at + SIDE, 0, 2, clientHeight);
      else ctx.fillRect(0, this.guide.at + TOP, clientWidth, 2);
    }
  }

  private paintDividers(ctx: CanvasRenderingContext2D, { dividerX, dividerY }: Grid) {
    ctx.fillStyle = this.colours.lineStrong;
    const { width, height } = this.size;
    if (dividerX !== undefined) ctx.fillRect(Math.round(dividerX) - 1, 0, 1, height);
    if (dividerY !== undefined) ctx.fillRect(0, Math.round(dividerY) - 1, width, 1);
  }

  private paintSelection(ctx: CanvasRenderingContext2D, grid: Grid) {
    const { area, look, active } = this.desk;
    const rect = rectOf(grid, area);
    if (!rect) return;
    ctx.fillStyle = ctx.strokeStyle = this.colours.own;
    // The cell where typing goes stays clear.
    const first = rectOf(grid, {
      ...active,
      toRow: look?.merged ? area.toRow : active.row,
      toCol: look?.merged ? area.toCol : active.col,
    });
    ctx.save();
    ctx.globalAlpha = 0.12;
    ctx.beginPath();
    ctx.rect(rect.x, rect.y, rect.w, rect.h);
    if (first) ctx.rect(first.x, first.y, first.w, first.h);
    ctx.fill('evenodd');
    ctx.restore();
    ctx.lineWidth = 2;
    ctx.strokeRect(rect.x, rect.y, rect.w - 1, rect.h - 1);
  }

  private paintPeople(ctx: CanvasRenderingContext2D, grid: Grid) {
    const { colours } = this;
    for (const [id, { name, cursor }] of this.desk.live.people) {
      const place = cursor && readSelection(cursor);
      if (!place || place.sheet !== this.desk.sheet) continue;
      const rect = rectOf(grid, place.area);
      if (!rect) continue;
      const colour = colours.people[id % colours.people.length] ?? colours.own;
      ctx.fillStyle = ctx.strokeStyle = colour;
      ctx.lineWidth = 2;
      ctx.strokeRect(rect.x, rect.y, rect.w - 1, rect.h - 1);
      ctx.globalAlpha = 0.1;
      ctx.fillRect(rect.x, rect.y, rect.w, rect.h);
      ctx.globalAlpha = 1;
      ctx.font = '600 11px Manrope, sans-serif';
      ctx.textBaseline = 'middle';
      const wide = ctx.measureText(name).width + 10;
      // Above the cells, or inside them on the first row.
      const top = rect.y >= 16 ? rect.y - 16 : rect.y;
      ctx.fillRect(rect.x - 1, top, wide, 16);
      ctx.fillStyle = colours.onPerson;
      ctx.fillText(name, rect.x + 4, top + 8.5);
    }
  }

  private paintBars(ctx: CanvasRenderingContext2D, grid: Grid, width: number, height: number) {
    const { colours } = this;
    const { area } = this.desk;
    ctx.fillStyle = colours.bar;
    ctx.fillRect(0, 0, width, TOP);
    ctx.fillRect(0, 0, SIDE, height);
    ctx.font = '600 11px Manrope, sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    const bar = (axis: 'rows' | 'cols') => {
      const [offsets, lines, from, to] =
        axis === 'cols'
          ? [grid.colOffsets, colsOf(grid), area.col, area.toCol]
          : [grid.rowOffsets, rowsOf(grid), area.row, area.toRow];
      const [edge, long] = axis === 'cols' ? [SIDE, width] : [TOP, height];
      ctx.save();
      ctx.beginPath();
      if (axis === 'cols') ctx.rect(SIDE, 0, width, TOP);
      else ctx.rect(0, TOP, SIDE, height);
      ctx.clip();
      lines.forEach((line, index) => {
        const start = (offsets[index] ?? 0) + edge;
        const end = (offsets[index + 1] ?? 0) + edge;
        if (end - start < 1 || start > long) return;
        const on = line >= from && line <= to;
        const name = axis === 'cols' ? columnName(line) : String(line + 1);
        if (on) {
          ctx.fillStyle = colours.barOn;
          if (axis === 'cols') ctx.fillRect(start, 0, end - start, TOP);
          else ctx.fillRect(0, start, SIDE, end - start);
        }
        ctx.fillStyle = colours.line;
        if (axis === 'cols') ctx.fillRect(Math.round(end), 0, 1, TOP);
        else ctx.fillRect(0, Math.round(end), SIDE, 1);
        ctx.fillStyle = on ? colours.barOnInk : colours.barInk;
        const middle = (start + end) / 2;
        const room = axis === 'cols' ? ctx.measureText(name).width + 2 : 10;
        if (end - start < room) return;
        if (axis === 'cols') ctx.fillText(name, middle, TOP / 2 + 1);
        else ctx.fillText(name, SIDE / 2, middle + 1);
      });
      ctx.restore();
    };
    bar('cols');
    bar('rows');
    ctx.textAlign = 'start';
    ctx.fillStyle = colours.lineStrong;
    ctx.fillRect(0, TOP, width, 1);
    ctx.fillRect(SIDE, 0, 1, height);
  }

  /** A picture of the file; null until it is there, and for one the browser cannot show. */
  private picture(id: string): ImageBitmap | null {
    const known = this.pictures.get(id);
    if (known !== undefined) return known;
    this.pictures.set(id, null);
    void this.loadPicture(id);
    return null;
  }

  private async loadPicture(id: string) {
    try {
      const bytes = (await this.desk.live.ask('picture', id)) as Uint8Array<ArrayBuffer>;
      const picture = await createImageBitmap(new Blob([bytes]));
      if (this.closed) return picture.close();
      this.pictures.set(id, picture);
      this.repaint();
    } catch (cause) {
      console.warn('A picture of the workbook cannot be shown.', cause);
    }
  }

  // Places

  /** What is under a point of the canvas. */
  at(x: number, y: number) {
    const { grid } = this;
    if (!grid) return null;
    const row = lineAt(grid.rowOffsets, rowsOf(grid), y - TOP);
    const col = lineAt(grid.colOffsets, colsOf(grid), x - SIDE);
    const bar = y < TOP ? (x < SIDE ? 'corner' : 'cols') : x < SIDE ? 'rows' : null;
    return { row, col, bar, edge: this.edgeAt(grid, bar, x, y) } as const;
  }

  /** The row or column whose end is under a point of its bar, and where it begins. */
  private edgeAt(grid: Grid, bar: 'corner' | 'cols' | 'rows' | null, x: number, y: number) {
    if (bar !== 'cols' && bar !== 'rows') return null;
    const [offsets, lines, sizes, at] =
      bar === 'cols'
        ? [grid.colOffsets, colsOf(grid), grid.colSizes, x - SIDE]
        : [grid.rowOffsets, rowsOf(grid), grid.rowSizes, y - TOP];
    const index = offsets.findIndex((end, place) => place > 0 && Math.abs(end - at) <= 4) - 1;
    const [line, end] = [lines[index], offsets[index + 1]];
    if (line === undefined || end === undefined) return null;
    const size = sizes?.[index] ?? end - (offsets[index] ?? 0);
    return { axis: bar, line, start: end - size };
  }

  /** Scrolls until a cell is seen whole. */
  async reveal(row: number, col: number) {
    const { desk, scroller } = this;
    const { sheet } = desk;
    let place: [number, number, number, number];
    try {
      place = await desk.live.ask('placeOf', sheet, row, col);
    } catch (cause) {
      console.warn('The cell to show is not there.', cause);
      return;
    }
    if (this.closed || desk.sheet !== sheet) return;
    const [x, y, width, height] = place;
    const room = this.size;
    // Frozen rows and columns cover the beginning.
    const { dividerX = 0, dividerY = 0 } = this.grid ?? {};
    const seen = (from: number, size: number, at: number, long: number, covered: number) => {
      if (from < covered) return at;
      if (from - covered < at) return from - covered;
      return from + size > at + long ? Math.min(from - covered, from + size - long) : at;
    };
    const left = seen(x, width, scroller.scrollLeft, room.width, dividerX);
    const top = seen(y, height, scroller.scrollTop, room.height, dividerY);
    if (left === scroller.scrollLeft && top === scroller.scrollTop) return;
    // Further than the sheet has gone so far.
    if (left + room.width > this.extent.width || top + room.height > this.extent.height) {
      this.extent = {
        width: Math.max(this.extent.width, left + room.width + SIDE),
        height: Math.max(this.extent.height, top + room.height + TOP),
      };
      await tick();
    }
    scroller.scrollTo(left, top);
  }
}
