<script lang="ts">
  import X from '@lucide/svelte/icons/x';
  import type { Snippet } from 'svelte';
  import { modalDialog } from './dialog';

  interface Props {
    title: string;
    /** DESIGN.md section 5: 560 px (share dialog) or 640 px. */
    width?: 560 | 640;
    /** The accessible name of the close button. */
    closeLabel?: string;
    onclose: () => void;
    children: Snippet;
    /** Right-aligned actions, primary last. */
    footer?: Snippet;
  }

  let { title, width = 640, closeLabel = 'Close', onclose, children, footer }: Props = $props();

  const id = $props.id();
</script>

<div class="fixed inset-0 z-40 overflow-y-auto bg-overlay p-4 lg:pt-14" role="presentation">
  <div
    class="mx-auto flex w-full flex-col rounded-dialog bg-raised shadow-popup {width === 560
      ? 'max-w-[560px]'
      : 'max-w-[640px]'}"
    role="dialog"
    aria-modal="true"
    aria-labelledby="{id}-title"
    tabindex="-1"
    {@attach modalDialog(() => onclose())}
  >
    <header class="flex h-16 items-center gap-3 border-b border-line px-5 sm:px-6">
      <h2 id="{id}-title" class="min-w-0 flex-1 truncate text-h2" {title}>{title}</h2>
      <button
        type="button"
        class="grid size-8 place-items-center rounded-control text-ink-2 hover:bg-hover max-md:size-11"
        aria-label={closeLabel}
        data-autofocus
        onclick={() => onclose()}
      >
        <X class="size-4" aria-hidden="true" />
      </button>
    </header>
    <div class="flex flex-col gap-6 px-5 py-5 sm:px-6">
      {@render children()}
    </div>
    {#if footer}
      <footer class="flex justify-end gap-3 border-t border-line px-5 py-4 sm:px-6">
        {@render footer()}
      </footer>
    {/if}
  </div>
</div>
