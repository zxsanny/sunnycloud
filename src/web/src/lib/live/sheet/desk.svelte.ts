import { areaOf, COLS, ROWS, writeSelection } from './places';
import type { LiveSheet } from './liveSheet.svelte';
import type { Area, Axis, Edit, Look, NumberFormat, Place, StylePatch, Tab, Way } from './protocol';
import { fromText, toText } from './tsv';

interface Cell {
  row: number;
  col: number;
}

/** What is being typed, and where it shows: in the cell or in the line above the sheet. */
export interface Draft {
  text: string;
  where: 'cell' | 'line';
  /** What the cell held, when the draft began with that. */
  was?: string;
}

/** More rows and columns at once are a slip of the hand. */
const MOST_LINES = 1000;

/** What one person has in front of them: the sheet, the selection, what is being typed. */
export class Desk {
  sheet = $state(0);
  /** Where the selection began; typing goes here. */
  active = $state.raw<Cell>({ row: 0, col: 0 });
  /** With every merged cell whole. */
  area = $state.raw<Area>(areaOf(0, 0, 0, 0));
  look = $state.raw<Look | null>(null);
  draft = $state.raw<Draft | null>(null);
  /** The sheet whose menu is open or whose name is being typed. */
  marked = $state<number | null>(null);
  /** Something on the sheet, or the sheet, is another one. */
  onchange: () => void = () => undefined;
  /** The active cell is to be seen. */
  onmove: () => void = () => undefined;

  /** The corner that moves with Shift. */
  private head: Cell = { row: 0, col: 0 };
  /** The copy these places were seen in. */
  private version = 0;
  private asked = 0;
  private reading: Promise<void> = Promise.resolve();
  /** `look` is of the selection as it is. */
  private looked = false;
  private copied: {
    text: string;
    from: [number, number] | null;
    inputs: string[][];
    /** Cells that were cut, to be emptied. */
    empties: { version: number; place: Place } | null;
  } | null = null;

  constructor(readonly live: LiveSheet) {
    live.onchange = () => void this.follow();
    live.desk = this;
    this.version = live.version;
    this.sheet = Math.max(
      0,
      live.tabs.findIndex((tab) => !tab.hidden),
    );
    this.select(0, 0);
  }

  get tab(): Tab | undefined {
    return this.live.tabs[this.sheet];
  }

  get mayEdit(): boolean {
    return this.live.mayEdit && !this.live.ended && (this.tab?.editable ?? false);
  }

  select(row: number, col: number, toRow = row, toCol = col) {
    this.active = { row, col };
    this.head = { row: toRow, col: toCol };
    this.showSelection(areaOf(row, col, toRow, toCol));
  }

  /** Whole rows or columns, from one to another. */
  selectLines(axis: Axis, from: number, to: number) {
    const area = axis === 'rows' ? areaOf(from, 0, to, COLS - 1) : areaOf(0, from, ROWS - 1, to);
    this.active = { row: area.row, col: area.col };
    this.head = { row: area.toRow, col: area.toCol };
    this.showSelection(area);
  }

  selectAll() {
    this.active = { row: 0, col: 0 };
    this.head = { row: ROWS - 1, col: COLS - 1 };
    this.showSelection(areaOf(0, 0, ROWS - 1, COLS - 1));
  }

  extendTo(row: number, col: number) {
    this.head = { row, col };
    this.showSelection(areaOf(this.active.row, this.active.col, row, col));
  }

  private showSelection(area: Area) {
    this.area = area;
    void this.readLook();
  }

  private readLook(): Promise<void> {
    this.reading = this.readNow();
    return this.reading;
  }

  /** Asks what is in the selection; an answer that a later question overtook is dropped. */
  private async readNow() {
    this.asked += 1;
    this.looked = false;
    const { asked, sheet, active, area } = this;
    try {
      const look = await this.live.ask('look', sheet, active.row, active.col, area);
      if (asked !== this.asked) return;
      this.look = look;
      this.looked = true;
      this.area = look.area;
      this.live.moveCursor(writeSelection(sheet, look.area));
    } catch (cause) {
      // The sheet went a moment ago; what follows moves the selection.
      console.warn('The selection could not be read.', cause);
    }
  }

  /** Somebody changed the workbook: the selection stays on the cells it was on. */
  private async follow(): Promise<void> {
    const { version, sheet, area, active, head } = this;
    const { live } = this;
    if (version !== live.version) {
      const cell = ({ row, col }: Cell) => ({ sheet, area: areaOf(row, col, row, col) });
      const { marked } = this;
      const { version: now, places } = await live.ask('moved', version, [
        { sheet, area },
        cell(active),
        cell(head),
        { sheet: marked ?? sheet, area: areaOf(0, 0, 0, 0) },
      ]);
      const [place, start, end, mark] = places;
      // Another selection, or a later change, came between.
      const other = this.sheet !== sheet || this.active !== active || this.marked !== marked;
      if (other || this.area !== area || this.version !== version) {
        return this.follow();
      }
      this.version = now;
      if (marked !== null) this.marked = mark?.sheet ?? null;
      if (place && start) {
        this.sheet = place.sheet;
        this.area = place.area;
        this.active = asIs(active, start.area);
        this.head = end ? asIs(head, end.area) : this.active;
      } else {
        if (this.draft) live.problem = { why: 'gone' };
        this.draft = null;
        this.head = this.active;
        this.area = areaOf(active.row, active.col, active.row, active.col);
      }
    }
    if (!this.tab || this.tab.hidden) this.showSheet(this.nearestSheet());
    await this.readLook();
    this.onchange();
  }

  private nearestSheet(): number {
    const { tabs } = this.live;
    const before = tabs.findLastIndex((tab, index) => index <= this.sheet && !tab.hidden);
    return before === -1
      ? Math.max(
          0,
          tabs.findIndex((tab) => !tab.hidden),
        )
      : before;
  }

  showSheet(sheet: number) {
    if (this.draft) void this.commit();
    this.sheet = sheet;
    this.select(0, 0);
    this.onchange();
    this.onmove();
  }

  async step(way: Way, options: { far?: boolean; extend?: boolean; from?: Cell } = {}) {
    const { far = false, extend = false } = options;
    const { sheet } = this;
    const from = options.from ?? (extend ? this.head : this.active);
    const go = (row: number, col: number) => {
      if (extend) this.extendTo(row, col);
      else this.select(row, col);
      this.onmove();
    };
    if (!far) {
      // At once, so that what is typed right after goes to the next cell; the engine knows hidden and merged ones.
      const [down, right] = { Up: [-1, 0], Down: [1, 0], Left: [0, -1], Right: [0, 1] }[way] as [
        number,
        number,
      ];
      const within = (at: number, count: number) => Math.min(Math.max(at, 0), count - 1);
      go(within(from.row + down, ROWS), within(from.col + right, COLS));
    }
    const { active, head } = this;
    const [row, col] = await this.live.ask('step', sheet, from.row, from.col, way, far);
    if (this.active !== active || this.head !== head || this.sheet !== sheet) return;
    if (head.row !== row || head.col !== col) go(row, col);
  }

  /** What Shift moves, to be brought into view. */
  get moving(): Cell {
    return this.head;
  }

  // Editing

  /** Begins to change the active cell, with what is in it or with `text` in its place. */
  async startDraft(where: Draft['where'], text?: string) {
    if (!this.mayEdit) return;
    if (text !== undefined) this.draft = { text, where };
    else if (this.draft) this.draft = { ...this.draft, where };
    else {
      const { active } = this;
      // A later question may overtake the one that is waited for.
      for (let last; !this.looked && this.reading !== last;) await (last = this.reading);
      if (active !== this.active || !this.looked) return;
      const was = this.look?.input ?? '';
      // Letters typed while the engine was asked come after what is there.
      const typed = (this.draft as Draft | null)?.text ?? '';
      this.draft = { text: was + typed, where, was };
    }
    this.onmove();
  }

  type(text: string) {
    if (this.draft) this.draft = { ...this.draft, text };
  }

  /** What was typed and is not in the workbook yet. */
  get unentered(): string | null {
    return this.draft && this.draft.text !== this.draft.was ? this.draft.text : null;
  }

  dropDraft() {
    this.draft = null;
  }

  /** Puts what was typed into the cell. False when it was not possible; the text is then still there. */
  async commit(): Promise<boolean> {
    const { draft, active, sheet } = this;
    if (!draft) return true;
    this.draft = null;
    if (draft.text === draft.was) return true;
    const cells = [{ ...active, input: draft.text }];
    const made = await this.live.edit(this.version, { type: 'cells', sheet, cells });
    // Back to it, unless something else has been begun since.
    if (!made && this.live.problem?.why === 'impossible' && !this.draft && sheet === this.sheet) {
      this.select(active.row, active.col);
      this.draft = draft;
      this.onmove();
    }
    return made;
  }

  clear() {
    if (this.mayEdit) void this.live.clear(this.version, { sheet: this.sheet, area: this.area });
  }

  style(patch: StylePatch) {
    this.make({ type: 'style', sheet: this.sheet, area: this.area, patch });
  }

  format(type: NumberFormat) {
    this.make({ type: 'format', sheet: this.sheet, area: this.area, format: { type } });
  }

  /** As many as are selected, before or after them. */
  insert(axis: Axis, after: boolean) {
    const [from, to] = this.lines(axis);
    const count = Math.min(to - from + 1, MOST_LINES);
    const at = after ? to + 1 : from;
    this.make({ type: 'lines', sheet: this.sheet, axis, at, count, insert: true });
  }

  remove(axis: Axis) {
    const [at, to] = this.lines(axis);
    this.make({ type: 'lines', sheet: this.sheet, axis, at, count: to - at + 1, insert: false });
  }

  resize(axis: Axis, at: number, pixels: number) {
    // Rows are measured in points, columns in digits seven pixels wide.
    const size = axis === 'rows' ? pixels * 0.75 : pixels / 7;
    this.make({ type: 'size', sheet: this.sheet, axis, at, size });
  }

  private lines(axis: Axis): [from: number, to: number] {
    const { row, col, toRow, toCol } = this.area;
    return axis === 'rows' ? [row, toRow] : [col, toCol];
  }

  async addSheet() {
    const names = this.live.tabs.map((tab) => tab.name.toLowerCase());
    let number = this.live.tabs.length + 1;
    while (names.includes(`sheet${number}`)) number += 1;
    const index = this.live.tabs.length;
    const made = await this.live.edit(this.live.version, {
      type: 'addSheet',
      index,
      name: `Sheet${number}`,
    });
    if (made) this.showSheet(index);
  }

  removeSheet(index: number) {
    this.make({ type: 'removeSheet', index });
  }

  renameSheet(sheet: number, name: string) {
    this.make({ type: 'renameSheet', sheet, name });
  }

  private make(edit: Edit) {
    if (this.live.mayEdit) void this.live.edit(this.version, edit);
  }

  // The clipboard

  /** The text for the clipboard. What cells that are cut refer to stays when they are pasted; `empty` takes them away. */
  async copy(cut: boolean): Promise<string> {
    const { sheet, area, version } = this;
    const { text, inputs } = await this.live.ask('copied', { sheet, area });
    const shown = toText(text);
    this.copied = {
      text: shown,
      from: cut ? null : [area.row, area.col],
      inputs,
      empties: cut ? { version, place: { sheet, area } } : null,
    };
    return shown;
  }

  /** Empties the cells that were cut, once the clipboard has them. */
  async empty() {
    const empties = this.copied?.empties;
    if (!this.copied || !empties) return;
    this.copied.empties = null;
    if (this.live.mayEdit) await this.live.clear(empties.version, empties.place);
  }

  /** Text from the clipboard, from this workbook or from anywhere. */
  async paste(text: string) {
    if (!this.mayEdit || text === '') return;
    const { sheet, area, copied, active } = this;
    const own = copied && sameText(copied.text, text) ? copied : null;
    const rows = own?.inputs ?? fromText(text);
    const { row, col } = area;
    const pasted = { sheet, row, col, from: own?.from ?? null, rows };
    if (!(await this.live.paste(this.version, pasted))) return;
    // The person may be somewhere else by now.
    if (this.sheet !== sheet || this.active !== active || this.draft) return;
    const wide = Math.max(...rows.map((cells) => cells.length));
    this.select(row, col, row + rows.length - 1, col + wide - 1);
  }
}

/** The same cell stays the same object, which is how others see that nobody has moved. */
const asIs = (cell: Cell, { row, col }: Cell) =>
  cell.row === row && cell.col === col ? cell : { row, col };

/** Windows gives lines back with other ends. */
const sameText = (left: string, right: string) =>
  left === right.replaceAll('\r\n', '\n').replace(/\n$/, '') || left === right;
