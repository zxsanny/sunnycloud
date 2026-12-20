<script lang="ts">
  import Pause from '@lucide/svelte/icons/pause';
  import { Button, ProgressBar } from '$lib/ui';
  import {
    percentDone,
    progressText,
    spaceText,
    timeLeftText,
    type Action,
    type RunView,
  } from './view';

  interface Props {
    run: RunView;
    actions: Action[];
    busy: Action | null;
    onact: (action: 'pause' | 'resume' | 'cancel') => void;
  }

  let { run, actions, busy, onact }: Props = $props();

  const paused = $derived(run.state === 'paused');
  const title = $derived(
    run.state === 'planning'
      ? 'Listing your Drive…'
      : paused
        ? 'Paused'
        : 'Copying your Google Drive',
  );
  const left = $derived(timeLeftText(run.timeLeftS));
  const space = $derived(spaceText(run));
</script>

<section
  class="flex flex-col gap-3 rounded-card border border-line bg-raised p-5"
  aria-labelledby="drive-progress-h"
>
  <h2 id="drive-progress-h" class="flex items-center gap-2 text-h3">
    {#if paused}<Pause class="size-4 text-warning" aria-hidden="true" />{/if}{title}
  </h2>
  {#if run.state === 'planning'}
    <p class="text-small text-ink-2">
      The server lists your Drive and checks that it fits in your free space. Nothing is copied
      before that.
    </p>
  {:else}
    <ProgressBar value={percentDone(run)} label="Google Drive import" {paused} />
    <p class="text-small" data-testid="drive-progress">{progressText(run)}</p>
    {#if left}<p class="text-small text-ink-2" data-testid="drive-time-left">{left}</p>{/if}
  {/if}
  {#if space}<p class="text-small text-ink-2" data-testid="drive-space">{space}</p>{/if}
  <p class="text-small text-ink-2">
    The copy runs on the server: you can close this page, and it goes on.
  </p>
  <div class="flex flex-wrap gap-2">
    {#if actions.includes('pause')}
      <Button loading={busy === 'pause'} onclick={() => onact('pause')}>Pause</Button>
    {/if}
    {#if actions.includes('resume')}
      <Button variant="primary" loading={busy === 'resume'} onclick={() => onact('resume')}>
        Resume
      </Button>
    {/if}
    {#if actions.includes('cancel')}
      <Button variant="danger-ghost" loading={busy === 'cancel'} onclick={() => onact('cancel')}>
        Cancel import
      </Button>
    {/if}
  </div>
</section>
