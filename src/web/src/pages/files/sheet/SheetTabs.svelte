<script lang="ts">
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash-2';
  import type { Desk } from '$lib/live/sheet';
  import { MENU_ITEM } from '$lib/ui';
  import type { MenuPlace } from '../browse';
  import MenuPopup from '../MenuPopup.svelte';

  /** The sheets of the workbook below the cells. */
  let { desk, ondone }: { desk: Desk; ondone: () => void } = $props();

  // Which sheet these are for is `desk.marked`, which stays on it when others add or delete sheets.
  let menu = $state<MenuPlace | null>(null);
  let typing = $state(false);
  const naming = $derived(typing ? desk.marked : null);
  const shown = $derived(
    desk.live.tabs.map((tab, sheet) => ({ ...tab, sheet })).filter((tab) => !tab.hidden),
  );
  const mayEdit = $derived(desk.live.mayEdit && !desk.live.ended);

  function rename(event: Event) {
    const { value } = event.currentTarget as HTMLInputElement;
    const sheet = naming;
    typing = false;
    const name = value.trim();
    if (sheet !== null && name !== '' && name !== desk.live.tabs[sheet]?.name) {
      desk.renameSheet(sheet, name);
    }
    ondone();
  }

  function nameKey(event: KeyboardEvent) {
    if (event.key === 'Enter') rename(event);
    else if (event.key === 'Escape') {
      event.preventDefault();
      typing = false;
      ondone();
    }
  }

  function nameSheet(sheet: number) {
    desk.marked = sheet;
    typing = true;
  }
</script>

<div class="flex min-w-0 items-center gap-1">
  {#if mayEdit}
    <button
      type="button"
      class="grid size-8 flex-none place-items-center rounded-control text-ink-2 hover:bg-hover"
      aria-label="New sheet"
      title="New sheet"
      onclick={() => void desk.addSheet().then(ondone)}
    >
      <Plus class="size-4" aria-hidden="true" />
    </button>
  {/if}
  <div class="flex min-w-0 gap-1 overflow-x-auto" role="tablist" aria-label="Sheets">
    {#each shown as { name, sheet } (name)}
      {#if naming === sheet}
        <input
          class="h-8 w-36 rounded-control border border-action bg-raised px-2 text-small text-ink"
          aria-label="Name of the sheet"
          value={name}
          maxlength="31"
          onkeydown={nameKey}
          onblur={rename}
          {@attach (field: HTMLInputElement) => field.select()}
        />
      {:else}
        <button
          type="button"
          role="tab"
          aria-selected={desk.sheet === sheet}
          class="h-8 max-w-48 flex-none truncate rounded-control px-3 text-small font-[650] {desk.sheet ===
          sheet
            ? 'bg-action-subtle text-action-on-subtle'
            : 'text-ink-2 hover:bg-hover'}"
          title={name}
          onclick={() => {
            desk.showSheet(sheet);
            ondone();
          }}
          ondblclick={() => mayEdit && nameSheet(sheet)}
          oncontextmenu={(event) => {
            event.preventDefault();
            if (!mayEdit) return;
            typing = false;
            desk.marked = sheet;
            menu = { x: event.clientX, y: event.clientY };
          }}
        >
          {name}
        </button>
      {/if}
    {/each}
  </div>
</div>

{#if menu && desk.marked !== null}
  {@const sheet = desk.marked}
  <MenuPopup place={menu} label="Sheet" onclose={() => (menu = null)}>
    {#snippet children(choose)}
      <button
        type="button"
        class={MENU_ITEM}
        role="menuitem"
        onclick={() => choose(() => nameSheet(sheet))}
      >
        <Pencil class="size-4" aria-hidden="true" />Rename
      </button>
      <button
        type="button"
        class={MENU_ITEM}
        role="menuitem"
        disabled={shown.length < 2}
        onclick={() => choose(() => desk.removeSheet(sheet))}
      >
        <Trash class="size-4" aria-hidden="true" />Delete
      </button>
    {/snippet}
  </MenuPopup>
{/if}
