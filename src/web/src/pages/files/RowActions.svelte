<script lang="ts">
  import Archive from '@lucide/svelte/icons/archive';
  import Download from '@lucide/svelte/icons/download';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import Eye from '@lucide/svelte/icons/eye';
  import FolderInput from '@lucide/svelte/icons/folder-input';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import History from '@lucide/svelte/icons/history';
  import Lock from '@lucide/svelte/icons/lock';
  import LogOut from '@lucide/svelte/icons/log-out';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import { tick } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { folderHref, folderStore, vaultFolderHref } from '$lib/files';
  import { navigate } from '$lib/router';
  import { transfer } from '$lib/transfer';
  import { Button, MENU_ITEM, menuItems, moveInMenu } from '$lib/ui';
  import { canEdit, opensHere } from './access.svelte';
  import { refusalText, rowRefusals } from './refusals.svelte';
  import { rowDialog } from './rowDialog.svelte';
  import VaultDeleteWarning from './VaultDeleteWarning.svelte';

  interface Props {
    node: NodeView;
    /** The share that gives access to the item; the one of the open folder unless the row is on another page. */
    shareId?: string | null;
    onopen?: (node: NodeView) => void;
    /** Gives up the access to a shared item; true when it is gone. Only the shared item itself has it. */
    onleave?: () => Promise<boolean>;
    /** Shows the versions of a file; the dialog of the open folder unless the row is on another page. */
    onversions?: () => void;
  }

  let { node, shareId = folderStore.shareId, onopen, onleave, onversions }: Props = $props();

  const editable = $derived(canEdit(shareId) && onleave === undefined);
  // The vault opens on its own page; from here it can only be opened, shared or deleted (AZ-4700, ADR-021), or left
  // when somebody shares it with the person.
  const isVault = $derived(node.vault === true);

  let open = $state(false);
  let confirming = $state<'delete' | 'leave' | null>(null);
  let busy = $state(false);
  let trigger: HTMLButtonElement | undefined = $state();
  let menu: HTMLDivElement | undefined = $state();
  let root: HTMLDivElement | undefined = $state();

  async function show() {
    open = true;
    confirming = null;
    await tick();
    menuItems(menu)[0]?.focus();
  }

  function hide() {
    open = false;
    confirming = null;
    trigger?.focus();
  }

  /** The menu closes and the focus is back on its button first, so the dialog returns the focus there. */
  function choose(next: 'share' | 'rename' | 'move' | 'download' | 'pack') {
    hide();
    if (next === 'download') void transfer.downloadItems([node], shareId);
    else rowDialog.current = { kind: next, nodes: [node] };
  }

  function showVersions() {
    hide();
    if (onversions) onversions();
    else rowDialog.current = { kind: 'versions', nodes: [node] };
  }

  function openItem() {
    hide();
    if (node.kind === 'folder') navigate(folderHref(node.node_id, shareId));
    else onopen?.(node);
  }

  function openVault() {
    hide();
    navigate(vaultFolderHref(node.node_id, shareId));
  }

  async function ask(question: 'delete' | 'leave') {
    confirming = question;
    await tick();
    menu?.querySelector<HTMLElement>('[role="group"] button')?.focus();
  }

  async function leave() {
    busy = true;
    rowRefusals.clear(node.node_id);
    const gone = (await onleave?.()) ?? false;
    busy = false;
    if (gone) return;
    hide();
    rowRefusals.set(node.node_id, 'You could not leave this share. Try again.');
  }

  async function remove() {
    busy = true;
    rowRefusals.clear(node.node_id);
    const result = await folderStore.deleteNode(node);
    busy = false;
    if (result.ok) return;
    hide();
    // Faults the app already reports (server, network, session) show as notices as well.
    rowRefusals.set(node.node_id, refusalText('delete', result.error));
  }

  function onkeydown(event: KeyboardEvent) {
    if (!open) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      hide();
      return;
    }
    if (event.key === 'Tab') {
      open = false;
      confirming = null;
      return;
    }
    moveInMenu(menu, event);
  }

  function onpointerdown(event: PointerEvent) {
    if (open && root && event.target instanceof Node && !root.contains(event.target)) {
      open = false;
      confirming = null;
    }
  }
</script>

<svelte:document {onpointerdown} />

<div class="relative flex justify-end" bind:this={root} role="presentation" {onkeydown}>
  <button
    bind:this={trigger}
    type="button"
    class="grid size-8 place-items-center rounded-control text-ink-2 hover:bg-hover"
    aria-label="Actions for {node.name}"
    aria-haspopup="menu"
    aria-expanded={open}
    title="Actions"
    onclick={() => (open ? hide() : show())}
  >
    <Ellipsis class="size-4" aria-hidden="true" />
  </button>
  {#if open}
    <div
      bind:this={menu}
      class="absolute top-full right-0 z-30 mt-1 flex w-56 flex-col rounded-card border border-line bg-raised py-1 text-left shadow-popup"
      role="menu"
      aria-label="Actions for {node.name}"
    >
      {#if confirming === 'leave'}
        <div class="flex flex-col gap-2 px-3 py-2" role="group" aria-label="Confirm leaving">
          <span class="text-small text-ink-2">
            Leave this {node.kind}? You lose access until it is shared with you again.
          </span>
          <div class="flex gap-2">
            <Button variant="danger" size="sm" loading={busy} onclick={leave}>Leave</Button>
            <Button variant="ghost" size="sm" disabled={busy} onclick={hide}>Cancel</Button>
          </div>
        </div>
      {:else if confirming === 'delete' && isVault}
        <VaultDeleteWarning {busy} ondelete={remove} oncancel={hide} />
      {:else if confirming === 'delete'}
        <div class="flex flex-col gap-2 px-3 py-2" role="group" aria-label="Confirm delete">
          <span class="text-small text-ink-2">Delete this {node.kind}?</span>
          <div class="flex gap-2">
            <Button variant="danger" size="sm" loading={busy} onclick={remove}>Delete</Button>
            <Button variant="ghost" size="sm" disabled={busy} onclick={hide}>Cancel</Button>
          </div>
        </div>
      {:else if isVault}
        <button type="button" class={MENU_ITEM} role="menuitem" onclick={openVault}>
          <Lock class="size-4" aria-hidden="true" />Open vault
        </button>
        {#if shareId === null}
          <button type="button" class={MENU_ITEM} role="menuitem" onclick={() => choose('share')}>
            <UserPlus class="size-4" aria-hidden="true" />Share…
          </button>
        {/if}
        {#if onleave}
          <hr class="my-1 border-line" />
          <button
            type="button"
            class="{MENU_ITEM} text-danger"
            role="menuitem"
            onclick={() => ask('leave')}
          >
            <LogOut class="size-4" aria-hidden="true" />Leave
          </button>
        {:else if editable && shareId === null}
          <hr class="my-1 border-line" />
          <button
            type="button"
            class="{MENU_ITEM} text-danger"
            role="menuitem"
            onclick={() => ask('delete')}
          >
            <Trash2 class="size-4" aria-hidden="true" />Delete
          </button>
        {/if}
      {:else}
        {#if shareId !== null && (node.kind === 'folder' || opensHere(node, shareId))}
          <button type="button" class={MENU_ITEM} role="menuitem" onclick={openItem}>
            {#if node.kind === 'folder'}
              <FolderOpen class="size-4" aria-hidden="true" />
            {:else}
              <Eye class="size-4" aria-hidden="true" />
            {/if}
            Open
          </button>
        {/if}
        <button type="button" class={MENU_ITEM} role="menuitem" onclick={() => choose('download')}>
          <Download class="size-4" aria-hidden="true" />Download
        </button>
        {#if node.kind === 'file' && canEdit(shareId)}
          <button type="button" class={MENU_ITEM} role="menuitem" onclick={showVersions}>
            <History class="size-4" aria-hidden="true" />Version history…
          </button>
        {/if}
        {#if shareId === null}
          <button type="button" class={MENU_ITEM} role="menuitem" onclick={() => choose('share')}>
            <UserPlus class="size-4" aria-hidden="true" />Share…
          </button>
        {/if}
        {#if editable}
          <button type="button" class={MENU_ITEM} role="menuitem" onclick={() => choose('pack')}>
            <Archive class="size-4" aria-hidden="true" />Zip…
          </button>
          <button type="button" class={MENU_ITEM} role="menuitem" onclick={() => choose('rename')}>
            <Pencil class="size-4" aria-hidden="true" />Rename…
          </button>
          <button type="button" class={MENU_ITEM} role="menuitem" onclick={() => choose('move')}>
            <FolderInput class="size-4" aria-hidden="true" />Move to…
          </button>
          <hr class="my-1 border-line" />
          <button
            type="button"
            class="{MENU_ITEM} text-danger"
            role="menuitem"
            onclick={() => ask('delete')}
          >
            <Trash2 class="size-4" aria-hidden="true" />Delete
          </button>
        {/if}
        {#if onleave}
          <hr class="my-1 border-line" />
          <button
            type="button"
            class="{MENU_ITEM} text-danger"
            role="menuitem"
            onclick={() => ask('leave')}
          >
            <LogOut class="size-4" aria-hidden="true" />Leave
          </button>
        {/if}
      {/if}
    </div>
  {/if}
</div>
