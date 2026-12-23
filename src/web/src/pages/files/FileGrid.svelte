<script lang="ts">
  import { tick, untrack } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { Skeleton } from '$lib/ui';
  import { browseHandlers, reveal, type MenuPlace } from './browse';
  import { rowRefusals } from './refusals.svelte';
  import RowActions from './RowActions.svelte';
  import type { Selection } from './selection.svelte';
  import Thumb from './Thumb.svelte';
  import { VAULT_HINT } from './vaultRow';
  import { ListViewport } from './viewport.svelte';
  import { itemWindow, nearEnd, PLACEHOLDER_LINES } from './virtualWindow';

  /** The mockup's tiles: at least 9.5 rem (152 px) wide, 12 px apart, a caption of fixed height under each. */
  const TILE_MIN = 152;
  const GAP = 12;
  /** 4 px gap plus the 36 px caption line. */
  const CAPTION = 40;

  /** The same props as the list: tiles are selected and opened as its rows are (AZ-4701). */
  let {
    items,
    more,
    onmore,
    onopen,
    onmenu,
    selection,
  }: {
    items: NodeView[];
    more: boolean;
    onmore: () => void;
    onopen: (node: NodeView) => void;
    /** Asks for the menu of the selection (AZ-4762). */
    onmenu: (place: MenuPlace) => void;
    selection: Selection;
  } = $props();

  const viewport = new ListViewport();
  const columns = $derived(Math.max(1, Math.floor((viewport.width + GAP) / (TILE_MIN + GAP))));
  const tile = $derived(Math.max(0, (viewport.width - GAP * (columns - 1)) / columns));
  const lineHeight = $derived(tile + CAPTION + GAP);
  const total = $derived(items.length + (more ? PLACEHOLDER_LINES * columns : 0));
  const win = $derived(
    itemWindow({
      scrolled: viewport.scrolled,
      viewport: viewport.viewport,
      total,
      lineHeight,
      perLine: columns,
    }),
  );
  const tiles = $derived(items.slice(win.start, Math.min(win.end, items.length)));
  const placeholders = $derived(
    Array.from({ length: Math.max(0, win.end - Math.max(win.start, items.length)) }, (_, at) => at),
  );

  $effect(() => {
    if (more && nearEnd(win, items.length, columns)) untrack(onmore);
  });

  let root: HTMLDivElement | undefined = $state();
  /** The focused tile, named only while it is rendered: the virtual list drops tiles out of sight. */
  const active = $derived.by(() => {
    const at = selection.indexOf(items);
    return at !== null && at >= win.start && at < win.end ? `entry-${selection.cursor}` : undefined;
  });
  const handlers = browseHandlers({
    items: () => items,
    selection: () => selection,
    perLine: () => columns,
    onopen: (node) => onopen(node),
    onmenu: (place) => onmenu(place),
    more: () => more,
    onmore: () => onmore(),
  });
  // The tile a key or the viewer moved to is scrolled into sight.
  $effect(() => {
    if (selection.revealed === 0) return;
    const at = untrack(() => selection.indexOf(items));
    const line = at === null ? 0 : Math.floor(at / untrack(() => columns));
    void tick().then(() => reveal(root, at, line * untrack(() => lineHeight)));
  });
</script>

<div {@attach viewport.attach} bind:this={root} data-virtual-list>
  <!-- The column count is the one CSS auto-fill gives for this width (the same formula as `columns`). The spaces
       above and below stand for the tile lines that are not rendered, as SVG height attributes: the CSP and the
       design rule allow no style attribute (AZ-3956). Each space takes one grid gap after or before it. -->
  <!-- Each tile is a row of the grid for assistive technology: the column count changes with the width. -->
  <ul
    class="group grid grid-cols-[repeat(auto-fill,minmax(9.5rem,1fr))] gap-3"
    role="grid"
    aria-label="Photo grid"
    aria-multiselectable="true"
    aria-activedescendant={active}
    tabindex="0"
    {...handlers}
  >
    {#if win.before > 0}
      <li class="col-span-full" aria-hidden="true">
        <svg class="block" width="1" height={Math.max(0, win.before - GAP)}></svg>
      </li>
    {/if}
    {#each tiles as node, at (node.node_id)}
      {@const refusal = rowRefusals.byId[node.node_id]}
      {@const picked = selection.has(node.node_id)}
      <li
        id="entry-{node.node_id}"
        class="flex min-w-0 flex-col gap-1 rounded-card p-1 select-none {picked
          ? 'bg-action-subtle'
          : 'hover:bg-hover'} {selection.cursor === node.node_id
          ? 'group-focus-visible:outline-2 group-focus-visible:outline-focus'
          : ''}"
        role="row"
        aria-label={node.name}
        aria-selected={picked}
        data-entry
        data-index={win.start + at}
      >
        <div class="contents" role="gridcell">
          <Thumb {node} class="aspect-square w-full" />
          <div class="flex h-9 min-w-0 items-center gap-1 text-small">
            <div class="flex min-w-0 flex-1 flex-col">
              <span class="truncate font-medium text-ink" title={node.name}>{node.name}</span>
              {#if refusal}
                <span class="truncate font-semibold text-danger" role="alert" title={refusal}
                  >{refusal}</span
                >
              {:else if node.vault}
                <span class="truncate text-ink-2">{VAULT_HINT}</span>
              {/if}
            </div>
            <div data-row-menu><RowActions {node} {onopen} /></div>
          </div>
        </div>
      </li>
    {/each}
    {#each placeholders as slot (slot)}
      <li class="flex flex-col gap-1" aria-hidden="true" data-placeholder>
        <Skeleton class="aspect-square w-full" />
        <div class="flex h-9 items-center"><Skeleton class="h-3 w-3/5" /></div>
      </li>
    {/each}
    {#if win.after > 0}
      <li class="col-span-full" aria-hidden="true">
        <svg class="block" width="1" height={Math.max(0, win.after - GAP)}></svg>
      </li>
    {/if}
  </ul>
</div>
