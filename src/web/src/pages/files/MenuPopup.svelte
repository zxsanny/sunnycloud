<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { menuItems, moveInMenu } from '$lib/ui';
  import type { MenuPlace } from './browse';

  /** A menu at the pointer (AZ-4762). `children` gets `choose`, which does something and closes the menu. */
  let {
    place,
    label,
    onclose,
    children,
  }: {
    place: MenuPlace;
    label: string;
    onclose: () => void;
    children: Snippet<[choose: (action: () => void) => void]>;
  } = $props();

  const EDGE = 8;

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
      {@render children(choose)}
    </div>
  </div>
</div>
