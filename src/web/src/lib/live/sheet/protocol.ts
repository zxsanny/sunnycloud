/** Cells from the first to the last, both included. */
export interface Area {
  row: number;
  col: number;
  toRow: number;
  toCol: number;
}

export interface Place {
  sheet: number;
  area: Area;
}

export type Axis = 'rows' | 'cols';

/** `Edit` of `src/excel/src/edit.rs`, as far as the page makes them. */
export type Edit =
  | { type: 'cells'; sheet: number; cells: { row: number; col: number; input: string }[] }
  | { type: 'lines'; sheet: number; axis: Axis; at: number; count: number; insert: boolean }
  | { type: 'size'; sheet: number; axis: Axis; at: number; size: number | null }
  | { type: 'style'; sheet: number; area: Area; patch: StylePatch }
  | { type: 'format'; sheet: number; area: Area; format: { type: NumberFormat } }
  | { type: 'addSheet'; index: number; name: string }
  | { type: 'removeSheet'; index: number }
  | { type: 'renameSheet'; sheet: number; name: string };

export interface StylePatch {
  bold?: boolean;
  italic?: boolean;
  textColor?: string;
  fillColor?: string;
  clear?: ('textColor' | 'fillColor')[];
}

export type NumberFormat =
  'automatic' | 'plainText' | 'number' | 'percent' | 'scientific' | 'currency' | 'date' | 'time';

export interface Tab {
  name: string;
  hidden: boolean;
  editable: boolean;
}

/** What a selection holds: `row` and `col` are its first cell, `input` what stands there. */
export interface Look {
  area: Area;
  row: number;
  col: number;
  merged: boolean;
  input: string;
  formatting: {
    numberFormat?: NumberFormat | 'custom';
    bold?: boolean;
    italic?: boolean;
    textColor?: string;
    fillColor?: string;
  } | null;
}

export interface Pasted {
  sheet: number;
  row: number;
  col: number;
  /** The first cell the text was copied from, when it was copied here: formulas move along. */
  from: [row: number, col: number] | null;
  rows: string[][];
}

export interface Copied {
  text: string[][];
  inputs: string[][];
}

export type Way = 'Up' | 'Down' | 'Left' | 'Right';

/** What the Worker does, by name. Those that may end with this copy being useless answer `false`. */
export interface Calls {
  open(state: Uint8Array): void;
  close(): void;
  missed(state: Uint8Array): boolean;
  follow(entry: Uint8Array): boolean;
  confirmed(): boolean;
  refused(): boolean;
  seen(): Uint8Array;
  next(): Uint8Array | null;
  /** These answer why it was not possible, in the words of `Refused` (`live_edit.md`), or null. */
  edit(version: number, edit: Edit): string | null;
  paste(version: number, pasted: Pasted): string | null;
  clear(version: number, place: Place): string | null;
  redo(): string | null;
  undo(): boolean;
  save(): Uint8Array;
  /** A drawing list as JSON (`paint.ts`). */
  frame(sheet: number, x: number, y: number, width: number, height: number): string;
  look(sheet: number, row: number, col: number, area: Area): Look;
  /** Where places seen in `version` are now, and which version that is. */
  moved(version: number, places: Place[]): { version: number; places: (Place | null)[] };
  step(sheet: number, row: number, col: number, way: Way, far: boolean): [number, number];
  placeOf(sheet: number, row: number, col: number): [number, number, number, number];
  copied(place: Place): Copied;
  picture(id: string): Uint8Array;
}

/** How the workbook stands after a call that may have changed it. */
export interface Standing {
  version: number;
  settled: boolean;
  canUndo: boolean;
  canRedo: boolean;
  /** Edits lost because somebody deleted their place. */
  givenUp: number;
  tabs: Tab[];
}

export interface ToWorker {
  id: number;
  call: keyof Calls;
  args: unknown[];
}

export interface FromWorker {
  id: number;
  value?: unknown;
  standing?: Standing;
  error?: string;
  /** The engine is not to be used any more. */
  broken?: boolean;
}
