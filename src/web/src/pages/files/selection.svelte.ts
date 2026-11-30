import { SvelteSet } from 'svelte/reactivity';
import type { NodeView } from '$lib/api';

/**
 * The rows the person ticked. Only loaded rows can be ticked (each has its own checkbox and there is no "select
 * all", 16 §7), and `pick` keeps only the ticked rows that are still loaded, so an action never reaches an entry
 * that is not on the page (a row deleted elsewhere drops out of the selection).
 */
export class Selection {
  readonly ids = new SvelteSet<string>();

  has(id: string): boolean {
    return this.ids.has(id);
  }

  toggle(id: string) {
    if (this.ids.has(id)) this.ids.delete(id);
    else this.ids.add(id);
  }

  drop(id: string) {
    this.ids.delete(id);
  }

  clear() {
    this.ids.clear();
  }

  /** The ticked rows among `loaded`, in listing order. */
  pick(loaded: NodeView[]): NodeView[] {
    return loaded.filter((node) => this.ids.has(node.node_id));
  }
}
