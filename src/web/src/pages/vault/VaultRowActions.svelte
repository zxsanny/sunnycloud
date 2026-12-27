<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import FileText from '@lucide/svelte/icons/file-text';
  import FolderInput from '@lucide/svelte/icons/folder-input';
  import Link from '@lucide/svelte/icons/link';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import { tick } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { folderStore } from '$lib/files';
  import { notices } from '$lib/notices';
  import { Button } from '$lib/ui';
  import { vault } from '$lib/vault';
  import { refusalText } from '../files/refusals.svelte';
  import { opensHere } from './opensHere';

  // As the files page's row menu, without links: a vault file cannot be shared. `label` is null when the name cannot be
  // read: such an entry can only be deleted.
  // `editable` is false for a vault shared with the person to view: then nothing can be changed.
  let {
    node,
    label,
    editable = true,
    onopen,
    onrename,
    onmove,
  }: {
    node: NodeView;
    label: string | null;
    editable?: boolean;
    onopen: () => void;
    onrename: () => void;
    onmove: () => void;
  } = $props();
  const shown = $derived(label ?? 'the unreadable item');

  let open = $state(false);
  let confirming = $state(false);
  let deleting = $state(false);
  let trigger: HTMLButtonElement | undefined = $state();
  let menu: HTMLDivElement | undefined = $state();
  let root: HTMLDivElement | undefined = $state();

  const ITEM =
    'flex h-10 w-full items-center gap-3 px-3 text-left text-row hover:bg-hover focus-visible:bg-hover disabled:cursor-not-allowed disabled:bg-sunken disabled:text-ink-3 disabled:hover:bg-sunken';

  const items = () => [
    ...(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]:not(:disabled)') ?? []),
  ];

  async function show() {
    open = true;
    confirming = false;
    await tick();
    items()[0]?.focus();
  }

  function hide() {
    open = false;
    confirming = false;
    trigger?.focus();
  }

  /** The menu closes and the focus is back on its button first, so a dialog returns the focus there. */
  function choose(next: () => void) {
    hide();
    next();
  }

  async function remove() {
    deleting = true;
    const result = await folderStore.deleteNode(node);
    deleting = false;
    if (result.ok) return;
    hide();
    notices.show({
      key: `vault-delete-${node.node_id}`,
      variant: 'danger',
      title: refusalText('delete', result.error),
      text: '',
      dismissible: true,
    });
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
      confirming = false;
      return;
    }
    const list = items();
    if (list.length === 0) return;
    const at = list.indexOf(document.activeElement as HTMLElement);
    const moves: Record<string, number> = {
      ArrowDown: at + 1,
      ArrowUp: at - 1,
      Home: 0,
      End: list.length - 1,
    };
    const to = moves[event.key];
    if (to === undefined) return;
    event.preventDefault();
    list[(to + list.length) % list.length]?.focus();
  }

  function onpointerdown(event: PointerEvent) {
    if (open && root && event.target instanceof Node && !root.contains(event.target)) {
      open = false;
      confirming = false;
    }
  }
</script>

<svelte:document {onpointerdown} />

<div class="relative flex justify-end" bind:this={root} role="presentation" {onkeydown}>
  <button
    bind:this={trigger}
    type="button"
    class="grid size-8 place-items-center rounded-control text-ink-2 hover:bg-hover"
    aria-label="Actions for {shown}"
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
      aria-label="Actions for {shown}"
    >
      {#if confirming}
        <div class="flex flex-col gap-2 px-3 py-2" role="group" aria-label="Confirm delete">
          <span class="text-small text-ink-2">Delete this {node.kind}?</span>
          <div class="flex gap-2">
            <Button variant="danger" size="sm" loading={deleting} onclick={remove}>Delete</Button>
            <Button variant="ghost" size="sm" disabled={deleting} onclick={hide}>Cancel</Button>
          </div>
        </div>
      {:else}
        {#if label !== null}
          {#if node.kind === 'file' && opensHere(label)}
            <button type="button" class={ITEM} role="menuitem" onclick={() => choose(onopen)}>
              <FileText class="size-4" aria-hidden="true" />Open
            </button>
          {/if}
          {#if node.kind === 'file'}
            <button
              type="button"
              class={ITEM}
              role="menuitem"
              onclick={() => choose(() => void vault.download(node))}
            >
              <Download class="size-4" aria-hidden="true" />Download
            </button>
          {/if}
          <button
            type="button"
            class={ITEM}
            role="menuitem"
            disabled
            title="Only someone who can open the vault can read its files, so a link would be of no use"
          >
            <Link class="size-4" aria-hidden="true" />No links to vault files
          </button>
          {#if editable}
            <button type="button" class={ITEM} role="menuitem" onclick={() => choose(onrename)}>
              <Pencil class="size-4" aria-hidden="true" />Rename…
            </button>
            <button type="button" class={ITEM} role="menuitem" onclick={() => choose(onmove)}>
              <FolderInput class="size-4" aria-hidden="true" />Move inside the vault…
            </button>
          {/if}
        {/if}
        {#if editable}
          <hr class="my-1 border-line" />
          <button
            type="button"
            class="{ITEM} text-danger"
            role="menuitem"
            onclick={async () => {
              confirming = true;
              await tick();
              menu?.querySelector<HTMLElement>('[role="group"] button')?.focus();
            }}
          >
            <Trash2 class="size-4" aria-hidden="true" />Delete
          </button>
        {/if}
      {/if}
    </div>
  {/if}
</div>
