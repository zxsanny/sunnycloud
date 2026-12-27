<script lang="ts">
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import File from '@lucide/svelte/icons/file';
  import Folder from '@lucide/svelte/icons/folder';
  import { tick, untrack } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { formatBytes, formatDate } from '$lib/format';
  import type { VaultEntry } from '$lib/vault';
  import { browseHandlers, reveal } from '../files/browse';
  import { rowRefusals } from '../files/refusals.svelte';
  import type { Selection } from '../files/selection.svelte';
  import VaultRowActions from './VaultRowActions.svelte';

  /**
   * The open folder of the vault: selected and opened as the files page's list is (AZ-4761), with the names the vault
   * opened. `onopen` gets only what can be opened: never an entry whose name cannot be read. The folder is read to its
   * end before it is shown, so there is no paging here.
   */
  let {
    entries,
    title,
    editable,
    selection,
    onopen,
    onrename,
    onmove,
  }: {
    entries: VaultEntry[];
    title: string;
    editable: boolean;
    selection: Selection;
    onopen: (node: NodeView) => void;
    onrename: (node: NodeView) => void;
    onmove: (node: NodeView) => void;
  } = $props();

  const UNREADABLE = 'A name that cannot be read';

  let root: HTMLDivElement | undefined = $state();
  const nodes = $derived(entries.map(({ node }) => node));
  const handlers = browseHandlers({
    items: () => nodes,
    selection: () => selection,
    lineStep: () => 1,
    onopen: (node) => {
      const entry = entries.find((item) => item.node.node_id === node.node_id);
      if (entry && entry.label !== null) onopen(node);
    },
    more: () => false,
    onmore: () => {},
  });

  // The row a key moved to is scrolled into sight; every row is rendered, so no offset is needed.
  $effect(() => {
    if (selection.revealed === 0) return;
    const at = untrack(() => selection.indexOf(nodes));
    void tick().then(() => reveal(root, at, 0));
  });

  const active = $derived(
    selection.indexOf(nodes) === null ? undefined : `entry-${selection.cursor}`,
  );

  /** The focus ring of the focused row, shown while the table has the keyboard focus. */
  const FOCUSED =
    'group-focus-visible:outline-2 group-focus-visible:-outline-offset-2 group-focus-visible:outline-focus';
</script>

<div class="rounded-card border border-line bg-raised" bind:this={root}>
  <!-- The table takes the focus and the keys; the focused row is its active descendant. -->
  <table
    class="group w-full table-fixed border-collapse"
    role="grid"
    aria-label="Files in {title}"
    aria-multiselectable="true"
    aria-activedescendant={active}
    tabindex="0"
    {...handlers}
  >
    <thead>
      <tr class="h-10 border-b border-line text-left text-small text-ink-2">
        <th class="px-3 font-[650]" scope="col">Name</th>
        <th class="hidden w-28 px-3 font-[650] sm:table-cell" scope="col">Size</th>
        <th class="hidden w-36 px-3 font-[650] md:table-cell" scope="col">Changed</th>
        <th class="w-14"><span class="sr-only">Actions</span></th>
      </tr>
    </thead>
    <tbody>
      {#each entries as { node, label }, at (node.node_id)}
        {@const picked = selection.has(node.node_id)}
        {@const refusal = rowRefusals.byId[node.node_id]}
        <tr
          id="entry-{node.node_id}"
          class="h-[52px] border-b border-line select-none last:border-b-0 {picked
            ? 'bg-action-subtle'
            : 'hover:bg-hover'} {selection.cursor === node.node_id ? FOCUSED : ''}"
          aria-label={label ?? UNREADABLE}
          aria-selected={picked}
          data-entry
          data-index={at}
        >
          <td class="px-3">
            <div class="flex min-w-0 items-center gap-3">
              {#if label === null}
                <CircleAlert class="size-5 flex-none text-ink-3" aria-hidden="true" />
              {:else if node.kind === 'folder'}
                <Folder class="size-5 flex-none text-action" aria-hidden="true" />
              {:else}
                <File class="size-5 flex-none text-ink-2" aria-hidden="true" />
              {/if}
              <div class="flex min-w-0 flex-col text-row">
                <span class="truncate" title={label}>{label ?? UNREADABLE}</span>
                {#if refusal}
                  <span
                    class="truncate text-small font-semibold text-danger"
                    role="alert"
                    title={refusal}>{refusal}</span
                  >
                {:else if label === null}
                  <span class="truncate text-small text-ink-2"
                    >Changed or damaged on the server. It cannot be opened.</span
                  >
                {/if}
              </div>
            </div>
          </td>
          <td class="hidden px-3 text-small text-ink-2 sm:table-cell"
            >{node.size === null || node.size === undefined ? '–' : formatBytes(node.size)}</td
          >
          <td class="hidden px-3 text-small text-ink-2 md:table-cell"
            >{formatDate(node.updated_at) || '–'}</td
          >
          <td class="px-2" data-row-menu>
            <VaultRowActions
              {node}
              {label}
              {editable}
              onopen={() => onopen(node)}
              onrename={() => onrename(node)}
              onmove={() => onmove(node)}
            />
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>
