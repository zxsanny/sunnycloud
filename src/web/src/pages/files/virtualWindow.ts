/** DESIGN §5: a file row is 52 px. Every row has this height, so a page arriving never moves the scroll position. */
export const ROW_HEIGHT = 52;
/** Epic NFR (16): at most 200 rows in the DOM, whatever the size of the folder. */
export const MAX_RENDERED = 200;
/** Lines rendered above and below the visible part, so a fast scroll does not show blank space. */
export const OVERSCAN_LINES = 10;
/** Placeholder lines kept after the last loaded row while the server has more pages. */
export const PLACEHOLDER_LINES = 3;

export interface WindowInput {
  /** Pixels of the list that are scrolled above the top of the viewport (0 while the list starts below it). */
  scrolled: number;
  /** Height of the viewport in pixels. */
  viewport: number;
  /** Items the layout reserves room for: the loaded rows plus the placeholders. */
  total: number;
  /** Height of one line in pixels: a row of the list, or a row of tiles of the grid with its gap. */
  lineHeight: number;
  /** Items on one line: 1 for the list, the column count for the grid. */
  perLine: number;
}

export interface ItemWindow {
  /** First rendered item (inclusive). */
  start: number;
  /** Last rendered item (exclusive). */
  end: number;
  /** Space in pixels above the first rendered line. */
  before: number;
  /** Space in pixels below the last rendered line. */
  after: number;
}

/**
 * The items to render for a scroll position: the visible lines plus the overscan, never more than `MAX_RENDERED`
 * items. The spaces above and below keep the full height of the list, so the scroll bar is that of all the items.
 */
export function itemWindow(input: WindowInput): ItemWindow {
  const perLine = Math.max(1, Math.floor(input.perLine));
  const lineHeight = Math.max(1, input.lineHeight);
  const total = Math.max(0, Math.floor(input.total));
  const lines = Math.ceil(total / perLine);
  const maxLines = Math.max(1, Math.floor(MAX_RENDERED / perLine));
  const wanted = Math.ceil(Math.max(0, input.viewport) / lineHeight) + 2 * OVERSCAN_LINES;
  const count = Math.min(maxLines, wanted, lines);
  const firstVisible = Math.floor(Math.max(0, input.scrolled) / lineHeight);
  const first = Math.max(0, Math.min(firstVisible - OVERSCAN_LINES, lines - count));
  const last = first + count;
  return {
    start: first * perLine,
    end: Math.min(total, last * perLine),
    before: first * lineHeight,
    after: (lines - last) * lineHeight,
  };
}

/** True when the rendered part reaches the last loaded lines: the next page is due. */
export function nearEnd(window: ItemWindow, loaded: number, perLine: number): boolean {
  return window.end >= loaded - Math.max(1, perLine) * OVERSCAN_LINES;
}
