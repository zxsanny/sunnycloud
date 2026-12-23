<script lang="ts">
  import Bold from '@lucide/svelte/icons/bold';
  import Italic from '@lucide/svelte/icons/italic';
  import PaintBucket from '@lucide/svelte/icons/paint-bucket';
  import Redo from '@lucide/svelte/icons/redo-2';
  import Rows from '@lucide/svelte/icons/table-properties';
  import TextColour from '@lucide/svelte/icons/baseline';
  import Undo from '@lucide/svelte/icons/undo-2';
  import type { Desk, NumberFormat } from '$lib/live/sheet';
  import type { MenuPlace } from '../browse';
  import MenuPopup from '../MenuPopup.svelte';

  let {
    desk,
    onlines,
    ondone,
  }: {
    desk: Desk;
    /** Opens the menu of rows and columns. */
    onlines: (place: MenuPlace) => void;
    /** The keyboard goes back to the cells. */
    ondone: () => void;
  } = $props();

  const FORMATS: Record<NumberFormat, string> = {
    automatic: 'Automatic',
    plainText: 'Plain text',
    number: 'Number',
    percent: 'Percent',
    scientific: 'Scientific',
    currency: 'Currency',
    date: 'Date',
    time: 'Time',
  };
  /** Of the file, not of the app: these are written into the workbook. */
  const COLOURS = {
    Black: '#000000',
    'Dark grey': '#595959',
    Grey: '#a6a6a6',
    White: '#ffffff',
    Red: '#c00000',
    Orange: '#ed7d31',
    Yellow: '#ffc000',
    Green: '#548235',
    Teal: '#1f7a8c',
    Blue: '#2f5fc4',
    Purple: '#7030a0',
    Pink: '#c2477f',
    'Light red': '#f8cbad',
    'Light yellow': '#ffe699',
    'Light green': '#c6e0b4',
    'Light blue': '#bdd7ee',
  };
  const BUTTON =
    'grid size-8 flex-none place-items-center rounded-control text-ink hover:bg-hover disabled:cursor-not-allowed disabled:text-ink-3 disabled:hover:bg-transparent aria-pressed:bg-action-subtle aria-pressed:text-action-on-subtle';

  let picking = $state<{ place: MenuPlace; what: 'textColor' | 'fillColor' } | null>(null);
  const formatting = $derived(desk.look?.formatting);
  const shut = $derived(!desk.mayEdit);

  const under = (event: MouseEvent): MenuPlace => {
    const { left, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: left, y: bottom + 4 };
  };

  function format(event: Event) {
    const { value } = event.currentTarget as HTMLSelectElement;
    desk.format(value as NumberFormat);
    ondone();
  }
</script>

<div class="flex flex-wrap items-center gap-1" role="toolbar" aria-label="Editing">
  <button
    type="button"
    class={BUTTON}
    aria-label="Undo"
    title="Undo (Ctrl+Z)"
    disabled={shut || !desk.live.canUndo}
    onclick={() => {
      desk.live.undo();
      ondone();
    }}><Undo class="size-4" aria-hidden="true" /></button
  >
  <button
    type="button"
    class={BUTTON}
    aria-label="Redo"
    title="Redo (Ctrl+Y)"
    disabled={shut || !desk.live.canRedo}
    onclick={() => {
      void desk.live.redo();
      ondone();
    }}><Redo class="size-4" aria-hidden="true" /></button
  >
  <span class="mx-1 h-5 w-px bg-line"></span>
  <button
    type="button"
    class={BUTTON}
    aria-label="Bold"
    title="Bold (Ctrl+B)"
    aria-pressed={formatting?.bold ?? false}
    disabled={shut}
    onclick={() => {
      desk.style({ bold: !formatting?.bold });
      ondone();
    }}><Bold class="size-4" aria-hidden="true" /></button
  >
  <button
    type="button"
    class={BUTTON}
    aria-label="Italic"
    title="Italic (Ctrl+I)"
    aria-pressed={formatting?.italic ?? false}
    disabled={shut}
    onclick={() => {
      desk.style({ italic: !formatting?.italic });
      ondone();
    }}><Italic class="size-4" aria-hidden="true" /></button
  >
  <button
    type="button"
    class={BUTTON}
    aria-label="Text colour"
    title="Text colour"
    aria-haspopup="menu"
    disabled={shut}
    onclick={(event) => (picking = { place: under(event), what: 'textColor' })}
    ><TextColour class="size-4" aria-hidden="true" /></button
  >
  <button
    type="button"
    class={BUTTON}
    aria-label="Fill colour"
    title="Fill colour"
    aria-haspopup="menu"
    disabled={shut}
    onclick={(event) => (picking = { place: under(event), what: 'fillColor' })}
    ><PaintBucket class="size-4" aria-hidden="true" /></button
  >
  <span class="mx-1 h-5 w-px bg-line"></span>
  <select
    class="h-8 rounded-control border border-line-strong bg-raised px-2 text-small text-ink disabled:cursor-not-allowed disabled:text-ink-3"
    aria-label="Number format"
    disabled={shut}
    value={formatting?.numberFormat ?? 'automatic'}
    onchange={format}
  >
    {#each Object.entries(FORMATS) as [value, text] (value)}
      <option {value}>{text}</option>
    {/each}
    {#if formatting?.numberFormat === 'custom'}
      <option value="custom" disabled>Other</option>
    {/if}
  </select>
  <button
    type="button"
    class="flex h-8 items-center gap-1.5 rounded-control px-2 text-small font-[650] text-ink hover:bg-hover disabled:cursor-not-allowed disabled:text-ink-3 disabled:hover:bg-transparent"
    aria-haspopup="menu"
    disabled={shut}
    onclick={(event) => onlines(under(event))}
  >
    <Rows class="size-4" aria-hidden="true" />Rows and columns
  </button>
</div>

{#if picking}
  {@const { place, what } = picking}
  <MenuPopup
    {place}
    label={what === 'textColor' ? 'Text colour' : 'Fill colour'}
    onclose={() => {
      picking = null;
      ondone();
    }}
  >
    {#snippet children(choose)}
      <div class="grid grid-cols-6 gap-1.5 px-3 py-2">
        {#each Object.entries(COLOURS) as [name, colour] (name)}
          <button
            type="button"
            role="menuitem"
            class="size-6 rounded-control border border-line-strong"
            aria-label={name}
            title={name}
            onclick={() => choose(() => desk.style({ [what]: colour }))}
            {@attach (swatch: HTMLElement) => {
              swatch.style.backgroundColor = colour;
            }}
          ></button>
        {/each}
      </div>
      <button
        type="button"
        role="menuitem"
        class="h-9 px-3 text-left text-small hover:bg-hover"
        onclick={() => choose(() => desk.style({ clear: [what] }))}
      >
        {what === 'textColor' ? 'Usual colour' : 'No fill'}
      </button>
    {/snippet}
  </MenuPopup>
{/if}
