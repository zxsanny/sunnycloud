<script lang="ts">
  import Folder from '@lucide/svelte/icons/folder';
  import Lock from '@lucide/svelte/icons/lock';
  import { tick, untrack } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { Skeleton } from '$lib/ui';
  import { browseHandlers, reveal, type MenuPlace } from './browse';
  import { foldersFirst, gridWindow, lineStep, topOf } from './gridLayout';
  import { rowRefusals } from './refusals.svelte';
  import RowActions from './RowActions.svelte';
  import type { Selection } from './selection.svelte';
  import Thumb from './Thumb.svelte';
  import { VAULT_HINT } from './vaultRow';
  import { ListViewport } from './viewport.svelte';
  import { nearEnd, PLACEHOLDER_LINES, type ItemWindow } from './virtualWindow';

  /** The mockup's tiles: at least 9.5 rem (152 px) wide, 12 px apart, a caption of fixed height under each. */
  const TILE_MIN = 152;
  const GAP = 12;
  /** 4 px gap plus the 36 px caption line. */
  const CAPTION = 40;
  /** A folder is a low tile, at least 14 rem wide: a small icon and the name to its right. */
  const FOLDER_MIN = 224;
  const FOLDER_HEIGHT = 48;
  /** The space between folders and files is two gaps. */
  const BETWEEN = GAP;

  /** The same props as the list: tiles are selected and opened as its rows are (AZ-4701). */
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
    /** Tiles can be dragged to a folder. */
    movable?: boolean;
  } = $props();

  const viewport = new ListViewport();
  const columnsOf = (min: number) => Math.max(1, Math.floor((viewport.width + GAP) / (min + GAP)));
  const columns = $derived(columnsOf(TILE_MIN));
  const tile = $derived(Math.max(0, (viewport.width - GAP * (columns - 1)) / columns));
  const groups = $derived(foldersFirst(items));
  /** The items in the order of the tiles: what the keys, ranges and `data-index` count in. */
  const ordered = $derived([...groups.folders, ...groups.files]);
  const parts = $derived({
    folders: {
      count: groups.folders.length,
      perLine: columnsOf(FOLDER_MIN),
      lineHeight: FOLDER_HEIGHT + GAP,
    },
    files: {
      count: groups.files.length + (more ? PLACEHOLDER_LINES * columns : 0),
      perLine: columns,
      lineHeight: tile + CAPTION + GAP,
    },
    between: BETWEEN,
  });
  const win = $derived(gridWindow(parts, viewport.scrolled, viewport.viewport));
  const folders = $derived(groups.folders.slice(win.folders.start, win.folders.end));
  const files = $derived(groups.files.slice(win.files.start, win.files.end));
  const placeholders = $derived(
    Array.from(
      { length: Math.max(0, win.files.end - Math.max(win.files.start, groups.files.length)) },
      (_, at) => at,
    ),
  );

  // While there are more pages the files end in placeholders, so some file line is near once the folders are passed.
  $effect(() => {
    if (more && win.files.end > 0 && nearEnd(win.files, groups.files.length, columns))
      untrack(onmore);
  });

  let root: HTMLDivElement | undefined = $state();
  /** The focused tile, named only while it is rendered: the virtual list drops tiles out of sight. */
  const active = $derived.by(() => {
    const shown = [...folders, ...files].some((node) => node.node_id === selection.cursor);
    return shown ? `entry-${selection.cursor}` : undefined;
  });
  const handlers = browseHandlers({
    items: () => ordered,
    selection: () => selection,
    lineStep: (index, down) =>
      lineStep({ ...parts, files: { ...parts.files, count: groups.files.length } }, index, down),
    onopen: (node) => onopen(node),
    onmenu: (place) => onmenu(place),
    more: () => more,
    onmore: () => onmore(),
  });
  // The tile a key or the viewer moved to is scrolled into sight.
  $effect(() => {
    if (selection.revealed === 0) return;
    const at = untrack(() => selection.indexOf(ordered));
    const top = at === null ? 0 : untrack(() => topOf(parts, at));
    void tick().then(() => reveal(root, at, top));
  });
</script>

{#snippet space(height: number)}
  {#if height > 0}
    <li class="col-span-full" aria-hidden="true">
      <svg class="block" width="1" height={Math.max(0, height - GAP)}></svg>
    </li>
  {/if}
{/snippet}

{#snippet entry(node: NodeView, index: number)}
  {@const refusal = rowRefusals.byId[node.node_id]}
  {@const picked = selection.has(node.node_id)}
  {@const folder = node.kind === 'folder'}
  <li
    id="entry-{node.node_id}"
    class="flex min-w-0 rounded-card select-none {folder
      ? 'h-12 items-center gap-3 pr-2 pl-3'
      : 'flex-col gap-1 p-1'} {over === node.node_id
      ? 'outline-2 outline-dashed outline-action'
      : ''} {picked
      ? 'bg-action-subtle'
      : folder
        ? 'bg-sunken hover:bg-hover'
        : 'hover:bg-hover'} {selection.cursor === node.node_id
      ? 'group-focus-visible:outline-2 group-focus-visible:outline-focus'
      : ''}"
    role="row"
    aria-label={node.name}
    aria-selected={picked}
    data-entry
    data-drop-folder={folder ? node.node_id : undefined}
    draggable={movable}
    data-index={index}
  >
    <div class="contents" role="gridcell">
      {#if node.vault}
        <Lock class="size-5 flex-none text-action" aria-label="Vault" />
      {:else if folder}
        <Folder class="size-5 flex-none text-action" aria-label="Folder" />
      {:else}
        <Thumb {node} class="aspect-square w-full" />
      {/if}
      <div class="flex h-9 min-w-0 items-center gap-1 text-small {folder ? 'flex-1' : ''}">
        <div class="flex min-w-0 flex-1 flex-col">
          <span class="truncate font-medium text-ink" title={node.name}>{node.name}</span>
          {#if refusal}
            <span class="truncate font-semibold text-danger" role="alert" title={refusal}
              >{refusal}</span
            >
          {:else if node.vault}
            <span class="truncate text-ink-2" title={VAULT_HINT}>{VAULT_HINT}</span>
          {/if}
        </div>
        <div data-row-menu><RowActions {node} {onopen} /></div>
      </div>
    </div>
  </li>
{/snippet}

{#snippet entries(nodes: NodeView[], part: ItemWindow, from: number)}
  {#each nodes as node, at (node.node_id)}
    {@render entry(node, from + part.start + at)}
  {/each}
{/snippet}

<div {@attach viewport.attach} bind:this={root} data-virtual-list>
  <!-- Folders first, as low tiles, then the files. The column counts are the ones CSS auto-fill gives for this width
       (the same formula as `columnsOf`). The spaces above and below stand for the tile lines that are not rendered, as
       SVG height attributes: the CSP and the design rule allow no style attribute (AZ-3956). Each space takes one grid
       gap after or before it. -->
  <!-- Each tile is a row of the grid for assistive technology: the column count changes with the width. -->
  <div
    class="group flex flex-col gap-6"
    role="grid"
    aria-label="Photo grid"
    aria-multiselectable="true"
    aria-activedescendant={active}
    tabindex="0"
    {...handlers}
  >
    {#if parts.folders.count > 0}
      <ul
        class="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-3"
        role="rowgroup"
        aria-label="Folders"
      >
        {@render space(win.folders.before)}
        {@render entries(folders, win.folders, 0)}
        {@render space(win.folders.after)}
      </ul>
    {/if}
    {#if parts.files.count > 0}
      <ul
        class="grid grid-cols-[repeat(auto-fill,minmax(9.5rem,1fr))] gap-3"
        role="rowgroup"
        aria-label="Files"
      >
        {@render space(win.files.before)}
        {@render entries(files, win.files, parts.folders.count)}
        {#each placeholders as slot (slot)}
          <li class="flex flex-col gap-1" aria-hidden="true" data-placeholder>
            <Skeleton class="aspect-square w-full" />
            <div class="flex h-9 items-center"><Skeleton class="h-3 w-3/5" /></div>
          </li>
        {/each}
        {@render space(win.files.after)}
      </ul>
    {/if}
  </div>
</div>
