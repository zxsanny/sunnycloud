import { SvelteSet } from 'svelte/reactivity';
import type { NodeView } from '$lib/api';

/** The keys held with a click or an arrow key: Ctrl (Cmd on a Mac) and Shift. */
export interface Modifiers {
  ctrl: boolean;
  shift: boolean;
}

/**
 * The selected rows of the open folder, chosen as in a file manager (AZ-4701): a click selects one row, Ctrl+click
 * adds or removes one, Shift+click selects the range from the anchor (the last row clicked without Shift), and the
 * arrow keys move the focused row (`cursor`). Only loaded rows can be selected (there is no "select all", 16 §7), and
 * `pick` keeps only the selected rows that are still loaded, so an action never reaches an entry that is not on the
 * page (a row deleted elsewhere drops out of the selection).
 */
export class Selection {
  readonly ids = new SvelteSet<string>();
  /** The focused row: where the arrow keys start and what Enter opens. */
  cursor = $state<string | null>(null);
  /** Counts the moves the view must scroll into sight (keyboard, viewer), not the clicks on a visible row. */
  revealed = $state(0);
  private anchor: string | null = null;

  has(id: string): boolean {
    return this.ids.has(id);
  }

  /** Only `id` is selected and focused. */
  only(id: string, reveal = false) {
    this.ids.clear();
    this.ids.add(id);
    this.focus(id, reveal);
    this.anchor = id;
  }

  /** Adds or removes `id`; it becomes the focus and the anchor of the next range. */
  toggle(id: string) {
    if (this.ids.has(id)) this.ids.delete(id);
    else this.ids.add(id);
    this.focus(id);
    this.anchor = id;
  }

  /** A click on the row at `index` of `items`. */
  click(items: NodeView[], index: number, keys: Modifiers) {
    const id = items[index]?.node_id;
    if (id === undefined) return;
    if (keys.shift) this.range(items, index, keys.ctrl);
    else if (keys.ctrl) this.toggle(id);
    else this.only(id);
  }

  /**
   * An arrow key: the focus moves by `step` rows, clamped to `items`. Shift extends the range from the anchor,
   * Ctrl moves the focus alone, no key selects the new row only. Returns the new index, or null for an empty list.
   */
  move(items: NodeView[], step: number, keys: Modifiers): number | null {
    if (items.length === 0) return null;
    const from = this.indexOf(items);
    const to =
      from === null
        ? step < 0
          ? items.length - 1
          : 0
        : Math.min(items.length - 1, Math.max(0, from + step));
    const id = items[to]?.node_id;
    if (id === undefined) return null;
    if (keys.shift) {
      this.range(items, to, keys.ctrl);
      this.revealed += 1;
    } else if (keys.ctrl) this.focus(id, true);
    else this.only(id, true);
    return to;
  }

  /** The focused row's index in `items`, or null when nothing loaded has the focus. */
  indexOf(items: NodeView[]): number | null {
    const at = this.cursor === null ? -1 : items.findIndex((node) => node.node_id === this.cursor);
    return at < 0 ? null : at;
  }

  drop(id: string) {
    this.ids.delete(id);
  }

  clear() {
    this.ids.clear();
    this.anchor = null;
  }

  /** Clears everything, the focus too: a new folder is open. */
  reset() {
    this.clear();
    this.cursor = null;
  }

  /** The selected rows among `loaded`, in listing order. */
  pick(loaded: NodeView[]): NodeView[] {
    return loaded.filter((node) => this.ids.has(node.node_id));
  }

  /** Selects the rows from the anchor to `index`; `add` keeps what was selected before. */
  private range(items: NodeView[], index: number, add: boolean) {
    const target = items[index];
    if (target === undefined) return;
    const anchorAt = this.anchor === null ? -1 : items.findIndex((n) => n.node_id === this.anchor);
    const from = anchorAt < 0 ? index : anchorAt;
    if (!add) this.ids.clear();
    for (const node of items.slice(Math.min(from, index), Math.max(from, index) + 1)) {
      this.ids.add(node.node_id);
    }
    this.cursor = target.node_id;
    this.anchor = items[from]?.node_id ?? target.node_id;
  }

  private focus(id: string, reveal = false) {
    this.cursor = id;
    if (reveal) this.revealed += 1;
  }
}
