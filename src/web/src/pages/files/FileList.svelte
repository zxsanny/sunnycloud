<script lang="ts">
  import { tick, untrack } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { formatBytes, formatDate } from '$lib/format';
  import { browseHandlers, reveal, type MenuPlace } from './browse';
  import { rowRefusals } from './refusals.svelte';
  import RowActions from './RowActions.svelte';
  import type { Selection } from './selection.svelte';
  import SkeletonRow from './SkeletonRow.svelte';
  import Thumb from './Thumb.svelte';
  import { VAULT_HINT } from './vaultRow';
  import { ListViewport } from './viewport.svelte';
  import { itemWindow, nearEnd, PLACEHOLDER_LINES, ROW_HEIGHT } from './virtualWindow';

  /**
   * `more`: the server has another page and it has not failed; `onmore` asks for it. `onopen` opens a folder or a
   * file (double click, Enter, a tap). Rows are selected as in a file manager (AZ-4701), with no checkboxes.
   */
  let {
    items,
    more,
    onmore,
    onopen,
    onmenu,
    selection,
    over = null,
    movable = false,
  }: {
    items: NodeView[];
    more: boolean;
    onmore: () => void;
    onopen: (node: NodeView) => void;
    /** Asks for the menu of the selection (AZ-4762). */
    onmenu: (place: MenuPlace) => void;
    selection: Selection;
    /** The folder a drag is over. */
    over?: string | null;
    /** Rows can be dragged to a folder. */
    movable?: boolean;
  } = $props();

  const viewport = new ListViewport();
  let root: HTMLDivElement | undefined = $state();
  const handlers = browseHandlers({
    items: () => items,
    selection: () => selection,
    lineStep: () => 1,
    onopen: (node) => onopen(node),
    onmenu: (place) => onmenu(place),
    more: () => more,
    onmore: () => onmore(),
  });
  const total = $derived(items.length + (more ? PLACEHOLDER_LINES : 0));
  const win = $derived(
    itemWindow({
      scrolled: viewport.scrolled,
      viewport: viewport.viewport,
      total,
      lineHeight: ROW_HEIGHT,
      perLine: 1,
    }),
  );
  const rows = $derived(items.slice(win.start, Math.min(win.end, items.length)));
  const placeholders = $derived(
    Array.from({ length: Math.max(0, win.end - Math.max(win.start, items.length)) }, (_, at) => at),
  );

  // Scrolling near the last loaded rows asks for the next page by the server's cursor.
  $effect(() => {
    if (more && nearEnd(win, items.length, 1)) untrack(onmore);
  });

  // The row a key or the viewer moved to is scrolled into sight.
  $effect(() => {
    if (selection.revealed === 0) return;
    const at = untrack(() => selection.indexOf(items));
    void tick().then(() => {
      // The sticky header sits above the first row.
      const header = root?.querySelector('thead')?.getBoundingClientRect().height ?? 0;
      reveal(root, at, header + (at ?? 0) * ROW_HEIGHT);
    });
  });

  /** The focus ring of the focused row, shown while the table has the keyboard focus. */
  const FOCUSED =
    'group-focus-visible:outline-2 group-focus-visible:-outline-offset-2 group-focus-visible:outline-focus';

  /** The focused row, named only while it is rendered: the virtual list drops rows out of sight. */
  const active = $derived.by(() => {
    const at = selection.indexOf(items);
    return at !== null && at >= win.start && at < win.end ? `entry-${selection.cursor}` : undefined;
  });

  const size = (node: NodeView) =>
    node.kind === 'file' && node.size !== null && node.size !== undefined
      ? formatBytes(node.size)
      : '';
</script>

<!-- The spaces above and below stand for the rows that are not rendered: a cell height attribute, since the
     CSP and the design rule allow no style attribute (AZ-3956). -->
<div {@attach viewport.attach} bind:this={root} data-virtual-list>
  <!-- The table takes the focus and the keys; the focused row is its active descendant. -->
  <table
    class="group w-full table-fixed border-collapse text-left"
    role="grid"
    aria-label="Files"
    aria-multiselectable="true"
    aria-activedescendant={active}
    tabindex="0"
    {...handlers}
  >
    <thead class="sticky top-0 z-10 bg-surface text-label text-ink-2 uppercase">
      <tr class="border-b border-line">
        <th class="px-2 py-2 font-bold" scope="col">Name</th>
        <th class="hidden w-24 px-2 py-2 text-right font-bold sm:table-cell" scope="col">Size</th>
        <th class="hidden w-32 px-2 py-2 font-bold md:table-cell" scope="col">Modified</th>
        <th class="w-14 px-2 py-2" scope="col"><span class="sr-only">Actions</span></th>
      </tr>
    </thead>
    <tbody>
      {#if win.before > 0}
        <tr aria-hidden="true"><td colspan="4" height={win.before}></td></tr>
      {/if}
      {#each rows as node, at (node.node_id)}
        {@const picked = selection.has(node.node_id)}
        {@const refusal = rowRefusals.byId[node.node_id]}
        <tr
          id="entry-{node.node_id}"
          class="h-[52px] scroll-mt-10 border-b border-line select-none {over === node.node_id
            ? 'bg-action-subtle outline-2 -outline-offset-2 outline-dashed outline-action'
            : picked
              ? 'bg-action-subtle'
              : 'hover:bg-hover'} {selection.cursor === node.node_id ? FOCUSED : ''}"
          aria-label={node.name}
          aria-selected={picked}
          data-entry
          data-drop-folder={node.kind === 'folder' ? node.node_id : undefined}
          draggable={movable}
          data-index={win.start + at}
        >
          <td class="px-2">
            <div class="flex min-w-0 items-center gap-3">
              <Thumb {node} class="size-10" />
              <div class="flex min-w-0 flex-col text-row">
                <span class="truncate font-medium text-ink" title={node.name}>{node.name}</span>
                {#if refusal}
                  <span
                    class="truncate text-small font-semibold text-danger"
                    role="alert"
                    title={refusal}>{refusal}</span
                  >
                {:else if node.vault}
                  <span class="truncate text-small text-ink-2">{VAULT_HINT}</span>
                {:else}
                  <span class="text-small text-ink-2 sm:hidden">{size(node)}</span>
                {/if}
              </div>
            </div>
          </td>
          <td class="hidden px-2 text-right text-small text-ink-2 sm:table-cell">{size(node)}</td>
          <td class="hidden px-2 text-small text-ink-2 md:table-cell"
            >{formatDate(node.updated_at) || '–'}</td
          >
          <td class="px-2" data-row-menu><RowActions {node} {onopen} /></td>
        </tr>
      {/each}
      {#each placeholders as slot (slot)}
        <SkeletonRow placeholder />
      {/each}
      {#if win.after > 0}
        <tr aria-hidden="true"><td colspan="4" height={win.after}></td></tr>
      {/if}
    </tbody>
  </table>
</div>
