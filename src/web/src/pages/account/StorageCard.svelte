<script lang="ts">
  import type { ApiError, Quota } from '$lib/api';
  import { ProgressBar, Skeleton } from '$lib/ui';
  import SectionError from './SectionError.svelte';
  import { quotaView } from './view';

  interface Props {
    quota: Quota | null;
    error: ApiError | null;
    onretry: () => void;
  }

  let { quota, error, onretry }: Props = $props();

  const view = $derived(quota ? quotaView(quota) : null);
</script>

<section
  class="flex flex-col gap-4 rounded-card bg-raised p-5 shadow-card"
  aria-labelledby="usage-h"
>
  <h2 id="usage-h" class="text-h2">Storage</h2>
  {#if error}
    <SectionError what="Storage could not be loaded." {error} {onretry} />
  {:else if view}
    <div class="flex flex-col gap-3">
      <p class="tabular-nums">
        <span class="text-h1">{view.used}</span>
        <span class="text-small text-ink-2"
          >{view.sharedFree === null ? `of ${view.limit} used` : 'used by you'}</span
        >
      </p>
      {#if view.sharedFree === null}
        <ProgressBar value={view.percent} label="Storage used" />
      {/if}
      {#if view.sharedLow}
        <p class="text-small font-semibold text-warning">
          The server is almost full. New uploads may be refused soon.
        </p>
      {/if}
      <ul class="flex flex-col gap-1 text-small text-ink-2 tabular-nums">
        <li class="flex justify-between gap-3">
          <span>Reserved for uploads in progress</span>
          <span class="font-semibold text-ink">{view.reserved}</span>
        </li>
        <li class="flex justify-between gap-3">
          {#if view.sharedFree === null}
            <span>Quota</span>
            <span class="font-semibold text-ink"
              >{view.limit}{view.serverDefault ? ' · server default' : ''}</span
            >
          {:else}
            <span>Free for everyone on this server</span>
            <span class="font-semibold text-ink">{view.sharedFree}</span>
          {/if}
        </li>
      </ul>
      <p class="text-small text-ink-2">
        Only the current version of each file counts. Previews and versions kept for recovery do
        not.{view.sharedFree === null ? ' Need more space? Ask your administrator.' : ''}
      </p>
    </div>
  {:else}
    <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading storage">
      <Skeleton class="h-7 w-40" />
      <Skeleton class="h-1.5 w-full" />
      <Skeleton class="h-3 w-3/4" />
      <Skeleton class="h-3 w-2/3" />
    </div>
  {/if}
</section>
