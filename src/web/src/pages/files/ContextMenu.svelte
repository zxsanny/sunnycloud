<script lang="ts">
  import Archive from '@lucide/svelte/icons/archive';
  import ArchiveRestore from '@lucide/svelte/icons/archive-restore';
  import Download from '@lucide/svelte/icons/download';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import History from '@lucide/svelte/icons/history';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import type { NodeView } from '$lib/api';
  import { folderStore, isZip } from '$lib/files';
  import { transfer } from '$lib/transfer';
  import { MENU_ITEM } from '$lib/ui';
  import type { MenuPlace } from './browse';
  import { canEdit } from './access.svelte';
  import MenuPopup from './MenuPopup.svelte';
  import { rowDialog } from './rowDialog.svelte';
  import { hasVault } from './vaultRow';

  /** The menu of a right click on the list (AZ-4762): it acts on every selected item, not only on the clicked one. */
  let {
    nodes,
    place,
    shareId,
    onopen,
    onclose,
  }: {
    nodes: NodeView[];
    place: MenuPlace;
    /** The share the folder is reached through; only the person's own items can be shared. */
    shareId: string | null;
    onopen: (node: NodeView) => void;
    onclose: () => void;
  } = $props();

  const single = $derived(nodes.length === 1 ? nodes[0] : undefined);
  // A vault has a passphrase to tell and encrypted files: it is shared alone and downloaded on its own page.
  const vault = $derived(hasVault(nodes));
  const label = $derived(
    single ? `Actions for ${single.name}` : `Actions for ${nodes.length} items`,
  );
  const zip = $derived(single !== undefined && isZip(single));
  /** Another zip of the folder can take the selection. */
  const hasZip = $derived(folderStore.items.some((item) => isZip(item) && !nodes.includes(item)));
  const what = $derived(single ? '' : ` ${nodes.length} items`);
</script>

<MenuPopup {place} {label} {onclose}>
  {#snippet children(choose)}
    <button
      type="button"
      class={MENU_ITEM}
      role="menuitem"
      disabled={single === undefined}
      onclick={() => choose(() => single && onopen(single))}
    >
      <FolderOpen class="size-4" aria-hidden="true" />{single && vault ? 'Open vault' : 'Open'}
    </button>
    {#if shareId === null}
      <button
        type="button"
        class={MENU_ITEM}
        role="menuitem"
        disabled={vault && single === undefined}
        onclick={() => choose(() => (rowDialog.current = { kind: 'share', nodes }))}
      >
        <UserPlus class="size-4" aria-hidden="true" />Share{what}…
      </button>
    {/if}
    <button
      type="button"
      class={MENU_ITEM}
      role="menuitem"
      disabled={vault}
      onclick={() => choose(() => void transfer.downloadItems(nodes, shareId))}
    >
      <Download class="size-4" aria-hidden="true" />Download{what}
    </button>
    {#if canEdit(shareId) && !vault}
      {#if zip}
        <button
          type="button"
          class={MENU_ITEM}
          role="menuitem"
          onclick={() => choose(() => single && onopen(single))}
        >
          <ArchiveRestore class="size-4" aria-hidden="true" />Extract…
        </button>
      {/if}
      <button
        type="button"
        class={MENU_ITEM}
        role="menuitem"
        onclick={() => choose(() => (rowDialog.current = { kind: 'pack', nodes }))}
      >
        <Archive class="size-4" aria-hidden="true" />Zip{what}…
      </button>
      {#if hasZip}
        <button
          type="button"
          class={MENU_ITEM}
          role="menuitem"
          onclick={() => choose(() => (rowDialog.current = { kind: 'addToZip', nodes }))}
        >
          <Archive class="size-4" aria-hidden="true" />Add{what} to a zip…
        </button>
      {/if}
    {/if}
    {#if single?.kind === 'file' && canEdit(shareId)}
      <button
        type="button"
        class={MENU_ITEM}
        role="menuitem"
        onclick={() => choose(() => (rowDialog.current = { kind: 'versions', nodes }))}
      >
        <History class="size-4" aria-hidden="true" />Version history…
      </button>
    {/if}
    {#if vault}
      <p class="px-3 py-2 text-small text-ink-2">
        {single
          ? 'Download a vault on the Vaults page.'
          : 'The selection has a vault. Share it alone, and download it on the Vaults page.'}
      </p>
    {/if}
  {/snippet}
</MenuPopup>
