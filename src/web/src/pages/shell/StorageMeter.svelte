<script lang="ts">
  import type { Quota } from '$lib/api';
  import { ProgressBar, Skeleton } from '$lib/ui';
  import { quotaView } from '../account/view';

  /** The quota view (`GET /api/v1/accounts/me/quota`), read once by the shell; null while it loads. */
  let { quota, failed }: { quota: Quota | null; failed: boolean } = $props();

  const id = $props.id();
  const view = $derived(quota ? quotaView(quota) : null);
</script>

<section
  class="flex flex-col gap-2 rounded-card border border-line bg-surface p-4"
  aria-labelledby="{id}-h"
>
  <div class="flex items-baseline justify-between gap-2">
    <h2 id="{id}-h" class="text-label text-ink-2 uppercase">Storage</h2>
    {#if view && view.sharedFree === null}<span class="text-small text-ink-2">{view.percent}%</span
      >{/if}
  </div>
  {#if view && view.sharedFree !== null}
    <p class="text-row">{view.used} <span class="text-small text-ink-2">used by you</span></p>
    <p class="text-small text-ink-2">{view.sharedFree} free for everyone</p>
    {#if view.sharedLow}
      <p class="text-small font-semibold text-warning">The server is almost full.</p>
    {/if}
  {:else if view}
    <p class="text-row">{view.used} <span class="text-small text-ink-2">of {view.limit}</span></p>
    <ProgressBar value={view.percent} label="Storage used" />
  {:else if failed}
    <p class="text-small text-ink-2">Storage use is not available right now.</p>
  {:else}
    <div class="flex flex-col gap-2" aria-busy="true" aria-label="Loading storage">
      <Skeleton class="h-4 w-3/4" />
      <Skeleton class="h-1.5 w-full" />
    </div>
  {/if}
</section>
