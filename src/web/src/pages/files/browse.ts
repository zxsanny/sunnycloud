import type { NodeView } from '$lib/api';
import type { Selection } from './selection.svelte';

/** A press this long on a touch screen selects instead of opening (AZ-4701). */
export const LONG_PRESS_MS = 500;

export interface BrowseOptions {
  items: () => NodeView[];
  /** Read through a function: the component's prop may be replaced. */
  selection: () => Selection;
  /** Items on one line: 1 for the list, the column count for the grid; Up and Down move by it. */
  perLine: () => number;
  onopen: (node: NodeView) => void;
  /** The server has another page; `onmore` asks for it when the focus reaches the last loaded item. */
  more: () => boolean;
  onmore: () => void;
}

/** The index of the item an event happened on, or null outside the items or on the item's menu. */
function entryOf(target: EventTarget | null): number | null | 'menu' {
  if (!(target instanceof Element)) return null;
  if (target.closest('[data-row-menu]')) return 'menu';
  const entry = target.closest('[data-entry]');
  return entry ? Number(entry.getAttribute('data-index')) : null;
}

/**
 * The handlers of a list or grid of entries, as in a file manager: click selects, Ctrl and Shift extend, a double
 * click opens, the arrow keys move the selection. On a touch screen a tap opens and a long press selects; while
 * something is selected a tap adds or removes. They go on the element that holds the entries and takes the focus.
 */
export function browseHandlers(options: BrowseOptions) {
  let pointer = 'mouse';
  let pressTimer: ReturnType<typeof setTimeout> | undefined;
  /** A long press selected an item; the click that follows it does nothing. */
  let pressed = false;

  const cancelPress = () => clearTimeout(pressTimer);
  const nodeAt = (at: number) => options.items()[at];
  const touchClick = (node: NodeView) => {
    const selection = options.selection();
    if (selection.ids.size > 0) selection.toggle(node.node_id);
    else options.onopen(node);
  };

  function step(event: KeyboardEvent): number | null {
    const items = options.items().length;
    switch (event.key) {
      case 'ArrowDown':
        return options.perLine();
      case 'ArrowUp':
        return -options.perLine();
      case 'ArrowRight':
        return 1;
      case 'ArrowLeft':
        return -1;
      case 'Home':
        return -items;
      case 'End':
        return items;
      default:
        return null;
    }
  }

  return {
    onpointerdown(event: PointerEvent) {
      pointer = event.pointerType;
      pressed = false;
      cancelPress();
      const at = entryOf(event.target);
      if (pointer !== 'touch' || typeof at !== 'number') return;
      pressTimer = setTimeout(() => {
        const node = nodeAt(at);
        if (node === undefined) return;
        pressed = true;
        options.selection().toggle(node.node_id);
      }, LONG_PRESS_MS);
    },
    // A scroll by touch cancels the pointer; lifting the finger before the time is a tap.
    onpointerup: cancelPress,
    onpointercancel: cancelPress,
    oncontextmenu(event: MouseEvent) {
      // A long press on a phone also asks for the browser's menu, maybe before the timer: never on an entry.
      if (pressed || (pointer === 'touch' && typeof entryOf(event.target) === 'number'))
        event.preventDefault();
    },
    onclick(event: MouseEvent) {
      if (pressed) {
        pressed = false;
        return;
      }
      const at = entryOf(event.target);
      if (at === 'menu') return;
      const selection = options.selection();
      const node = at === null ? undefined : nodeAt(at);
      if (at === null || node === undefined) selection.clear();
      else if (pointer === 'touch') touchClick(node);
      else
        selection.click(options.items(), at, {
          ctrl: event.ctrlKey || event.metaKey,
          shift: event.shiftKey,
        });
    },
    ondblclick(event: MouseEvent) {
      const at = entryOf(event.target);
      const node = typeof at === 'number' ? nodeAt(at) : undefined;
      if (pointer !== 'touch' && node !== undefined) options.onopen(node);
    },
    onkeydown(event: KeyboardEvent) {
      // Keys on a row's menu button or inside its menu belong to that menu.
      if (event.target !== event.currentTarget) return;
      const items = options.items();
      const selection = options.selection();
      const ctrl = event.ctrlKey || event.metaKey;
      const by = step(event);
      if (by !== null) {
        event.preventDefault();
        const to = selection.move(items, by, { ctrl, shift: event.shiftKey });
        if (to !== null && to >= items.length - 1 && options.more()) options.onmore();
        return;
      }
      const at = selection.indexOf(items);
      const node = at === null ? undefined : items[at];
      if (event.key === 'Escape') selection.clear();
      else if (node === undefined) return;
      else if (event.key === 'Enter') {
        // Consumed, so the key press does not reach the Close button of the viewer it opens.
        event.preventDefault();
        // Once per press: a key held down would download a vault file again and again.
        if (!event.repeat) options.onopen(node);
      } else if (event.key === ' ') {
        event.preventDefault();
        if (ctrl) selection.toggle(node.node_id);
        else selection.only(node.node_id);
      }
    },
  };
}

/** Scrolls the item at `index` into sight; one not rendered by the virtual list is brought to the middle first. */
export function reveal(root: HTMLElement | undefined, index: number | null, offset: number) {
  if (!root || index === null) return;
  const entry = root.querySelector(`[data-index="${index}"]`);
  if (entry) {
    // jsdom has no scrollIntoView.
    entry.scrollIntoView?.({ block: 'nearest' });
    return;
  }
  const top = root.getBoundingClientRect().top + globalThis.scrollY + offset;
  globalThis.scrollTo?.({ top: Math.max(0, top - globalThis.innerHeight / 2) });
}
