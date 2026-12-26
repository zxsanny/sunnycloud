<script lang="ts">
  import { untrack } from 'svelte';
  import { areaName, Desk, type LiveSheet } from '$lib/live/sheet';
  import { MENU_ITEM } from '$lib/ui';
  import type { MenuPlace } from '../browse';
  import MenuPopup from '../MenuPopup.svelte';
  import SheetGrid from './SheetGrid.svelte';
  import SheetTabs from './SheetTabs.svelte';
  import SheetToolbar from './SheetToolbar.svelte';

  /** A workbook with everything to edit it. */
  let { live }: { live: LiveSheet } = $props();

  const desk = untrack(() => new Desk(live));
  let grid: SheetGrid | undefined = $state();
  let lines = $state<MenuPlace | null>(null);
  const toCells = () => grid?.focus();
  const place = $derived(areaName(desk.area));
  const [rows, cols] = $derived([
    desk.area.toRow - desk.area.row + 1,
    desk.area.toCol - desk.area.col + 1,
  ]);
  const many = (count: number, one: string) => (count === 1 ? one : `${count} ${one}s`);

  function lineKey(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === 'Enter' && !event.altKey) {
      event.preventDefault();
      void desk.commit();
      void desk.step('Down');
      toCells();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      desk.dropDraft();
      toCells();
    }
  }
</script>

{#if live.mayEdit}
  <SheetToolbar {desk} onlines={(at) => (lines = at)} ondone={toCells} />
{/if}
<div class="flex items-stretch gap-2">
  <output
    class="flex h-8 w-28 flex-none items-center justify-center truncate rounded-control border border-line px-2 font-code text-small text-ink-2"
    aria-label="Selected cells">{place}</output
  >
  <input
    class="h-8 min-w-0 flex-1 rounded-control border border-line bg-raised px-2 font-code text-small text-ink"
    aria-label="What is in the cell"
    readonly={!desk.mayEdit}
    value={desk.draft?.text ?? desk.look?.input ?? ''}
    onfocus={() => {
      if (!desk.draft) void desk.startDraft('line');
    }}
    oninput={(event) => desk.type(event.currentTarget.value)}
    onkeydown={lineKey}
    onblur={() => desk.draft?.where === 'line' && void desk.commit()}
    spellcheck="false"
    autocomplete="off"
  />
</div>
<SheetGrid bind:this={grid} {desk} label={place} onmenu={(at) => (lines = at)} />
<SheetTabs {desk} ondone={toCells} />

{#if lines}
  <MenuPopup
    place={lines}
    label="Rows and columns"
    onclose={() => {
      lines = null;
      toCells();
    }}
  >
    {#snippet children(choose)}
      {#each [{ text: `Insert ${many(rows, 'row')} above`, act: () => desk.insert('rows', false) }, { text: `Insert ${many(rows, 'row')} below`, act: () => desk.insert('rows', true) }, { text: `Insert ${many(cols, 'column')} left`, act: () => desk.insert('cols', false) }, { text: `Insert ${many(cols, 'column')} right`, act: () => desk.insert('cols', true) }, { text: `Delete ${many(rows, 'row')}`, act: () => desk.remove('rows') }, { text: `Delete ${many(cols, 'column')}`, act: () => desk.remove('cols') }] as { text, act } (text)}
        <button type="button" class={MENU_ITEM} role="menuitem" onclick={() => choose(act)}>
          {text}
        </button>
      {/each}
    {/snippet}
  </MenuPopup>
{/if}
