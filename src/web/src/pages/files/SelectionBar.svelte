<script lang="ts">
  import FolderInput from '@lucide/svelte/icons/folder-input';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import X from '@lucide/svelte/icons/x';
  import type { Snippet } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { folderStore } from '$lib/files';
  import { Button } from '$lib/ui';
  import MoveDialog from './MoveDialog.svelte';
  import { refusalText, rowRefusals } from './refusals.svelte';
  import type { Selection } from './selection.svelte';
  import VaultDeleteWarning from './VaultDeleteWarning.svelte';
  import { hasVault } from './vaultRow';

  /**
   * `loaded`: the rows on the page; the actions reach only the ticked ones among them. The page of an open vault gives
   * its own move dialog (`mover`): what is selected there lies in the vault, so it moves and is deleted as any item.
   */
  let {
    selection,
    loaded,
    opening = 'open',
    movable = () => true,
    mover,
  }: {
    selection: Selection;
    loaded: NodeView[];
    /** What a double click does, for the hint. */
    opening?: string;
    movable?: (nodes: NodeView[]) => boolean;
    mover?: Snippet<[NodeView[], (moved: NodeView[]) => void, () => void]>;
  } = $props();

  const picked = $derived(selection.pick(loaded));
  const withVault = $derived(mover === undefined && hasVault(picked));
  let confirming = $state(false);
  let deleting = $state(false);
  let moving = $state<NodeView[] | null>(null);
  let outcome = $state<string | null>(null);

  const count = (n: number) => `${n} ${n === 1 ? 'item' : 'items'}`;

  async function remove() {
    const targets = [...picked];
    deleting = true;
    outcome = null;
    let refused = 0;
    // One call per ticked row; a refusal stays next to its row, the deleted rows leave the listing and the selection.
    for (const node of targets) {
      rowRefusals.clear(node.node_id);
      const result = await folderStore.deleteNode(node);
      if (result.ok) {
        selection.drop(node.node_id);
      } else {
        refused += 1;
        rowRefusals.set(node.node_id, refusalText('delete', result.error));
      }
    }
    deleting = false;
    confirming = false;
    if (refused > 0) outcome = `${count(refused)} could not be deleted; see the rows.`;
  }

  function moved(nodes: NodeView[]) {
    for (const node of nodes) selection.drop(node.node_id);
    const refused = (moving?.length ?? 0) - nodes.length;
    outcome = refused > 0 ? `${count(refused)} could not be moved; see the rows.` : null;
  }
</script>

<!-- The slot keeps its height when nothing is selected: the bar appearing on the first click of a double click
     would move the list under the pointer, and the second click would land on another row (AZ-4701). -->
<div class="min-h-[50px]">
  {#if picked.length > 0 || outcome}
    <div
      class="flex flex-wrap items-center gap-3 rounded-card border border-line bg-action-subtle px-4 py-2"
      role="toolbar"
      aria-label="Selected items"
    >
      {#if picked.length > 0}
        <span class="text-small font-semibold text-action-on-subtle"
          >{count(picked.length)} selected</span
        >
        {#if confirming && withVault}
          <div class="rounded-card border border-line bg-raised">
            <VaultDeleteWarning
              busy={deleting}
              ondelete={remove}
              oncancel={() => (confirming = false)}
            />
          </div>
        {:else if confirming}
          <div
            class="flex items-center gap-2"
            role="group"
            aria-label="Confirm delete of the selection"
          >
            <span class="text-small text-ink-2">Delete {count(picked.length)}?</span>
            <Button variant="danger" size="sm" loading={deleting} onclick={remove}>Delete</Button>
            <Button
              variant="ghost"
              size="sm"
              disabled={deleting}
              onclick={() => (confirming = false)}
            >
              Cancel
            </Button>
          </div>
        {:else}
          {#if !withVault && movable(picked)}
            <Button size="sm" onclick={() => (moving = [...picked])}>
              <FolderInput class="size-4" aria-hidden="true" />Move to…
            </Button>
          {/if}
          <Button variant="danger-ghost" size="sm" onclick={() => (confirming = true)}>
            <Trash2 class="size-4" aria-hidden="true" />Delete
          </Button>
          <Button variant="ghost" size="sm" onclick={() => selection.clear()}>
            <X class="size-4" aria-hidden="true" />Clear selection
          </Button>
        {/if}
      {/if}
      {#if outcome}
        <p class="text-small font-semibold text-danger" role="alert">{outcome}</p>
        <Button variant="ghost" size="sm" onclick={() => (outcome = null)}>Dismiss</Button>
      {/if}
    </div>
  {:else}
    <p class="flex h-[50px] items-center px-4 text-small text-ink-2">
      <span class="pointer-coarse:hidden"
        >Click to select, Ctrl or Shift to select more, double-click to {opening}.</span
      >
      <span class="hidden pointer-coarse:inline">Tap to {opening}, press and hold to select.</span>
    </p>
  {/if}
</div>
{#if moving}
  {#if mover}
    {@render mover(moving, moved, () => (moving = null))}
  {:else}
    <MoveDialog nodes={moving} onmoved={moved} onclose={() => (moving = null)} />
  {/if}
{/if}
