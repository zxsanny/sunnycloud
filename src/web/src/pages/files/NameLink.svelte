<script lang="ts">
  import type { NodeView } from '$lib/api';
  import {
    contentUrl,
    folderHref,
    folderStore,
    noticeIfOffline,
    vaultFolderHref,
  } from '$lib/files';
  import { opensHere } from './access.svelte';

  /** `shareId`: the share that gives access to the item, when it is not one of the open folder. */
  let {
    node,
    onopen,
    shareId = folderStore.shareId,
  }: { node: NodeView; onopen: (node: NodeView) => void; shareId?: string | null } = $props();
</script>

{#if node.kind === 'folder'}
  <!-- A vault's folder holds encrypted names: it opens on the vault page. -->
  <a
    class="truncate font-medium text-ink hover:underline"
    href={node.vault ? vaultFolderHref(node.node_id, shareId) : folderHref(node.node_id, shareId)}
    title={node.name}
  >
    {node.name}
  </a>
{:else if opensHere(node, shareId)}
  <button
    type="button"
    class="truncate text-left font-medium text-ink hover:underline"
    title={node.name}
    onclick={() => onopen(node)}
  >
    {node.name}
  </button>
{:else}
  <a
    class="truncate font-medium text-ink hover:underline"
    href={contentUrl(node.node_id, shareId)}
    download={node.name}
    onclick={() => void noticeIfOffline(node.node_id, shareId, node.name)}
    title={node.name}
  >
    {node.name}
  </a>
{/if}
