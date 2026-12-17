<script lang="ts">
  import Lock from '@lucide/svelte/icons/lock';
  import type { Snippet } from 'svelte';

  // The frame of the screens before the vault is open: one narrow column with its heading.
  let {
    title,
    badge = false,
    children,
  }: { title: string; badge?: boolean; children: Snippet } = $props();
</script>

<section class="mx-auto mt-6 flex w-full max-w-[560px] flex-col gap-5">
  {#if badge}
    <span class="grid size-14 place-items-center rounded-card bg-action-subtle text-action">
      <Lock class="size-6" aria-hidden="true" />
    </span>
  {/if}
  <h1 class="text-h1">{title}</h1>
  {@render children()}
</section>
