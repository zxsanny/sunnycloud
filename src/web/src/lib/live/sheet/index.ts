/** Workbooks that several people edit at once. Loaded when the first one is opened; the engine then loads in a Worker. */
export { coloursOn } from './colours';
export { Desk } from './desk.svelte';
export { LiveSheet, type Problem, type SheetOptions } from './liveSheet.svelte';
export {
  colsOf,
  lineAt,
  paintCells,
  rectOf,
  rowsOf,
  type Frame,
  type Grid,
  type Palette,
} from './paint';
export { areaName, columnName, readSelection } from './places';
export type { NumberFormat, StylePatch } from './protocol';
