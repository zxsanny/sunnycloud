<script lang="ts">
  import type { Snippet } from 'svelte';
  import { BrandMark } from '$lib/ui';

  interface Props {
    title: string;
    /** The day the text last changed, as people read it. */
    updated: string;
    children: Snippet;
  }

  let { title, updated, children }: Props = $props();
</script>

<main class="flex min-h-screen flex-col items-center bg-surface px-4 py-10 md:px-6">
  <div class="flex w-full max-w-[720px] flex-col gap-6">
    <BrandMark />
    <div class="flex flex-col gap-1">
      <h1 class="text-h1">{title}</h1>
      <p class="text-small text-ink-2">
        Last updated {updated}. <a class="text-link underline" href="/">Go to sunnycloud</a>
      </p>
    </div>
    {@render children()}
  </div>
</main>
