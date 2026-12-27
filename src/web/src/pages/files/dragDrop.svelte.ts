import type { NodeView } from '$lib/api';
import { droppedOf, type Dropped } from './upload/dropTree';
import { hasVault } from './vaultRow';

/** Marks a drag of our own rows. The value is the drag's number, so a drag from another tab is never taken for it. */
const ITEMS = 'application/x-sunnycloud-items';

export interface DragDropOptions {
  /** Whether the person may change the open folder. */
  editable: () => boolean;
  /** The entries on the page. */
  items: () => NodeView[];
  /** What a drag that starts on `node` takes: the whole selection when `node` is part of it. */
  take: (node: NodeView) => NodeView[];
  /** The folders from the top to the open one. */
  trail: () => NodeView[];
  /** Rows were dropped on a folder; `trail` leads to it from the top. */
  onmove: (nodes: NodeView[], trail: NodeView[]) => void;
  /** Files of the computer were dropped; `folder` is null for the open folder. */
  onfiles: (drop: Dropped, folder: NodeView | null) => void;
  /** Files of the computer were dropped on a vault: they must not land beside it unencrypted. */
  onvault: () => void;
}

const inside = (event: Event, selector: string) =>
  event.target instanceof Element ? event.target.closest(selector) : null;

/** What follows the pointer: the name of one row, or how many there are. The browser copies the element at once. */
function showCount(data: DataTransfer, nodes: NodeView[]) {
  const image = document.createElement('div');
  image.className =
    'fixed -top-40 left-0 max-w-64 truncate rounded-control border border-action bg-raised px-3 py-2 text-small font-semibold text-ink';
  image.textContent = nodes.length === 1 ? (nodes[0]?.name ?? '') : `${nodes.length} items`;
  document.body.append(image);
  data.setDragImage(image, -12, -12);
  setTimeout(() => image.remove());
}

/**
 * Drag and drop on the Files page: rows go onto a folder row or the path above the list to move them, and files of the
 * computer go into the folder under the pointer, else into the open one. The handlers go on the element that holds the
 * path and the list; a folder that takes a drop carries `data-drop-folder` with its id.
 */
export class DragDrop {
  /** The folder under the pointer that would take the drop. */
  over = $state<string | null>(null);
  /** Files of the computer are over the page and would go into the open folder. */
  onPage = $state(false);
  private dragged: NodeView[] = [];
  private touched = false;
  private count = 0;

  constructor(private readonly options: DragDropOptions) {}

  readonly handlers = {
    onpointerdown: (event: PointerEvent) => {
      this.touched = event.pointerType === 'touch';
    },
    ondragstart: (event: DragEvent) => this.start(event),
    ondragover: (event: DragEvent) => this.move(event),
    ondragleave: () => this.reset(),
    ondragend: () => {
      this.dragged = [];
      this.reset();
    },
    ondrop: (event: DragEvent) => this.drop(event),
  };

  private reset() {
    this.over = null;
    this.onPage = false;
  }

  private start(event: DragEvent) {
    this.dragged = [];
    const id = inside(event, '[data-entry]')?.id.replace(/^entry-/, '');
    const node = this.options.items().find((item) => item.node_id === id);
    // Not a row: a link or marked text, which the browser drags by itself.
    if (node === undefined || !event.dataTransfer) return;
    // On a touch screen a long press selects (AZ-4701); the browser would start a drag with it.
    if (this.touched || !this.options.editable() || inside(event, '[data-row-menu]')) {
      event.preventDefault();
      return;
    }
    const nodes = this.options.take(node);
    // A vault stays where it is, as in the menus.
    if (hasVault(nodes)) {
      event.preventDefault();
      return;
    }
    this.dragged = nodes;
    this.count += 1;
    event.dataTransfer.setData(ITEMS, String(this.count));
    event.dataTransfer.effectAllowed = 'move';
    showCount(event.dataTransfer, nodes);
  }

  /** The path to the folder under the pointer; null when there is none. */
  private targetOf(event: DragEvent): NodeView[] | null {
    const id = inside(event, '[data-drop-folder]')?.getAttribute('data-drop-folder');
    if (!id) return null;
    const trail = this.options.trail();
    const at = trail.findIndex((folder) => folder.node_id === id);
    if (at >= 0) return trail.slice(0, at + 1);
    const folder = this.options.items().find((item) => item.node_id === id);
    return folder ? [...trail, folder] : null;
  }

  /** What of the dragged rows can go to `target`: not a folder into itself, not a row that is there already. */
  private movable(target: NodeView | undefined): NodeView[] {
    if (!target || target.vault || !this.options.editable()) return [];
    if (this.dragged.some((node) => node.node_id === target.node_id)) return [];
    return this.dragged.filter((node) => node.parent_id !== target.node_id);
  }

  private move(event: DragEvent) {
    const types = event.dataTransfer?.types ?? [];
    const target = this.targetOf(event)?.at(-1);
    if (types.includes(ITEMS)) {
      const takes = this.movable(target).length > 0;
      // Without this the browser shows that nothing can be dropped here.
      if (takes) event.preventDefault();
      this.over = takes ? (target?.node_id ?? null) : null;
      return;
    }
    // Also where nothing can be uploaded: the browser would open the file in place of the page.
    event.preventDefault();
    const files = types.includes('Files') && this.options.editable();
    this.over = files && target && !target.vault ? target.node_id : null;
    this.onPage = files && target === undefined;
  }

  private drop(event: DragEvent) {
    event.preventDefault();
    this.reset();
    const trail = this.targetOf(event);
    const target = trail?.at(-1);
    if (event.dataTransfer?.types?.includes(ITEMS)) {
      const own = event.dataTransfer.getData(ITEMS);
      const nodes = own === String(this.count) ? this.movable(target) : [];
      this.dragged = [];
      if (trail && nodes.length > 0) this.options.onmove(nodes, trail);
      return;
    }
    if (!this.options.editable()) return;
    const dropped = droppedOf(event.dataTransfer);
    if (dropped.files.length === 0 && dropped.folders.length === 0) return;
    if (target?.vault) this.options.onvault();
    else this.options.onfiles(dropped, target ?? null);
  }
}
