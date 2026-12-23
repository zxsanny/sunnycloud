<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import { onMount } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { transfer } from '$lib/transfer';
  import { MENU_ITEM, menuItems, moveInMenu } from '$lib/ui';
  import type { MenuPlace } from './browse';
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

  const EDGE = 8;

  const single = $derived(nodes.length === 1 ? nodes[0] : undefined);
  // A vault has a passphrase to tell and encrypted files: it is shared alone and downloaded on its own page.
  const vault = $derived(hasVault(nodes));
  const label = $derived(
    single ? `Actions for ${single.name}` : `Actions for ${nodes.length} items`,
  );
  const what = $derived(single ? '' : ` ${nodes.length} items`);

  let menu: HTMLDivElement | undefined = $state();
  let size = $state({ width: 0, height: 0 });
  /** Inside the window, also for a click near its right or lower edge. */
  const inside = (at: number, length: number, room: number) =>
    Math.max(EDGE, Math.min(at, room - length - EDGE));
  const left = $derived(inside(place.x, size.width, globalThis.innerWidth));
  const top = $derived(inside(place.y, size.height, globalThis.innerHeight));

  let before: Element | null = null;
  const scrolled = globalThis.scrollY;
  onMount(() => {
    before = document.activeElement;
    if (menu) size = menu.getBoundingClientRect();
    menuItems(menu)[0]?.focus({ preventScroll: true });
  });

  /** The focus goes back to the list, so its keys work on and a dialog that opens now returns it there. */
  function close() {
    if (before instanceof HTMLElement) before.focus({ preventScroll: true });
    onclose();
  }

  function choose(action: () => void) {
    // Before the menu closes: a closed menu has no items any more.
    action();
    close();
  }

  function onkeydown(event: KeyboardEvent) {
    // The keys of the list and of the page are not for the menu's items.
    event.stopPropagation();
    if (event.key === 'Escape') {
      event.preventDefault();
      close();
    } else if (event.key === 'Tab') close();
    else moveInMenu(menu, event);
  }

  /** The scroll of an arrow key just before the menu key is told when the menu is already open. */
  function onscroll() {
    if (globalThis.scrollY !== scrolled) close();
  }

  function onpointerdown(event: PointerEvent) {
    if (!(event.target instanceof Node && menu?.contains(event.target))) close();
  }
</script>

<svelte:document {onpointerdown} />
<svelte:window {onscroll} onresize={close} onblur={close} />

<!-- The place of the menu is made by empty drawings of that size: the CSP and the design rule allow no style
     attribute (AZ-3956). -->
<div class="pointer-events-none fixed inset-0 z-40 overflow-hidden">
  <svg class="block" width="1" height={top} aria-hidden="true"></svg>
  <div class="flex items-start">
    <svg class="block flex-none" width={left} height="1" aria-hidden="true"></svg>
    <div
      bind:this={menu}
      class="pointer-events-auto flex w-56 flex-none flex-col rounded-card border border-line bg-raised py-1 text-left shadow-popup"
      role="menu"
      tabindex="-1"
      aria-label={label}
      {onkeydown}
      oncontextmenu={(event) => event.preventDefault()}
    >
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
      {#if vault}
        <p class="px-3 py-2 text-small text-ink-2">
          {single
            ? 'Download a vault on the Vaults page.'
            : 'The selection has a vault. Share it alone, and download it on the Vaults page.'}
        </p>
      {/if}
    </div>
  </div>
</div>
