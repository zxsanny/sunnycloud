<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import type { NodeView } from '$lib/api';
  import { folderHref } from '$lib/files';

  /** `shareId`: the trail starts at the folder somebody shared, below the page that lists such items. */
  let {
    trail,
    shareId = null,
    over = null,
  }: {
    trail: NodeView[];
    shareId?: string | null;
    /** The folder a drag is over. */
    over?: string | null;
  } = $props();

  const root = (node: NodeView) => shareId === null && node.parent_id === null;
  const label = (node: NodeView) => (root(node) ? 'Files' : node.name);
</script>

<nav aria-label="Breadcrumb" class="min-w-0 flex-1">
  <ol class="flex min-w-0 flex-wrap items-center gap-1 text-small text-ink-2 sm:flex-nowrap">
    {#if shareId !== null}
      <li class="flex flex-none items-center">
        <a class="rounded-control text-link hover:underline" href="/shared">Shared with me</a>
      </li>
    {/if}
    {#each trail as node, at (node.node_id)}
      {@const last = at === trail.length - 1}
      <li class="flex max-w-full min-w-0 items-center gap-1">
        {#if at > 0 || shareId !== null}<ChevronRight
            class="size-4 flex-none"
            aria-hidden="true"
          />{/if}
        {#if last}
          <span class="truncate font-semibold text-ink" aria-current="page" title={node.name}>
            {label(node)}
          </span>
        {:else}
          <a
            class="truncate rounded-control text-link hover:underline {over === node.node_id
              ? 'outline-2 outline-dashed outline-action'
              : ''}"
            data-drop-folder={node.node_id}
            href={root(node) ? '/' : folderHref(node.node_id, shareId)}
          >
            {label(node)}
          </a>
        {/if}
      </li>
    {/each}
  </ol>
</nav>
