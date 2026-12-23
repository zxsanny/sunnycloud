import type * as Excel from '$excel-wasm/sunnycloud_excel';
import type { Calls, FromWorker, Standing, Tab, ToWorker } from './protocol';

type Module = Pick<typeof Excel, 'Sheets' | 'Way'>;

/** These change nothing, so nobody has to hear how the workbook stands. */
const READS = new Set<keyof Calls>([
  'close',
  'seen',
  'next',
  'save',
  'frame',
  'look',
  'moved',
  'step',
  'placeOf',
  'copied',
  'picture',
]);

/** Told apart from another person's at the same place in the log. */
const randomId = () => crypto.getRandomValues(new Uint32Array(1))[0] ?? 0;

/** The workbook of one page, in the Worker: answers every message in the order they came. */
export function serve({ Sheets, Way }: Module): (message: ToWorker) => FromWorker {
  let open: Excel.Sheets | null = null;
  const sheets = () => {
    if (!open) throw new Error('no workbook is open');
    return open;
  };
  const text = JSON.stringify;
  const close = () => {
    open?.free();
    open = null;
  };

  const calls: Calls = {
    open(state) {
      close();
      open = new Sheets(state);
    },
    close,
    missed: (state) => sheets().missed(state),
    follow: (entry) => sheets().follow(entry),
    confirmed: () => sheets().confirmed(),
    refused: () => sheets().refused(),
    seen: () => sheets().seen(),
    next: () => sheets().to_send() ?? null,
    edit: (version, edit) => sheets().edit(randomId(), version, text(edit)) ?? null,
    paste: (version, pasted) => sheets().paste(randomId(), version, text(pasted)) ?? null,
    clear: (version, { sheet, area }) =>
      sheets().clear(randomId(), version, sheet, text(area)) ?? null,
    redo: () => sheets().redo(randomId()) ?? null,
    undo: () => sheets().undo(randomId()),
    save: () => sheets().save(),
    frame: (...view) => sheets().frame(...view),
    look: (sheet, row, col, area) => JSON.parse(sheets().look(sheet, row, col, text(area))),
    moved: (version, places) => ({
      version: sheets().version(),
      places: places.map((place) => JSON.parse(sheets().moved(version, text(place)) ?? 'null')),
    }),
    step(sheet, row, col, way, far) {
      const [toRow = row, toCol = col] = sheets().step(sheet, row, col, Way[way], far);
      return [toRow, toCol];
    },
    placeOf(sheet, row, col) {
      const [x = 0, y = 0, width = 0, height = 0] = sheets().place_of(sheet, row, col);
      return [x, y, width, height];
    },
    copied: ({ sheet, area }) => JSON.parse(sheets().copied(sheet, text(area))),
    picture: (id) => sheets().picture(id),
  };

  const standing = (): Standing => {
    const now = sheets();
    return {
      version: now.version(),
      settled: now.settled(),
      canUndo: now.can_undo(),
      canRedo: now.can_redo(),
      givenUp: now.given_up(),
      tabs: JSON.parse(now.sheets()) as Tab[],
    };
  };

  return ({ id, call, args }) => {
    try {
      const value = (calls[call] as (...args: unknown[]) => unknown)(...args);
      return READS.has(call) ? { id, value } : { id, value, standing: standing() };
    } catch (cause) {
      // The engine itself gave up: what it holds in memory is not to be trusted.
      const broken = cause instanceof WebAssembly.RuntimeError;
      return { id, error: cause instanceof Error ? cause.message : String(cause), broken };
    }
  };
}
