<script lang="ts">
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import { Button } from '$lib/ui';
  import { finishText, type Action, type RunView } from './view';

  interface Props {
    run: RunView;
    actions: Action[];
    busy: Action | null;
    onsync: (on: boolean) => void;
    onagain: () => void;
  }

  let { run, actions, busy, onsync, onagain }: Props = $props();

  /** A run that keeps in sync is `syncing`; turning the switch off ends it `done`. */
  const syncing = $derived(run.state === 'syncing');

  function toggle(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    // The switch shows the run's state, not the click: it moves when the server's answer or frame says so.
    input.checked = syncing;
    onsync(!syncing);
  }
</script>

<section
  class="flex flex-col gap-3 rounded-card border border-line bg-raised p-5"
  aria-labelledby="drive-done-h"
>
  <h2 id="drive-done-h" class="flex items-center gap-2 text-h3">
    <CircleCheck class="size-4 text-success" aria-hidden="true" />Copied
  </h2>
  <p class="text-body" data-testid="drive-finished">{finishText(run)}</p>
  {#if actions.includes('keep-in-sync')}
    <div class="flex items-center justify-between gap-4">
      <label class="text-small font-[650]" for="drive-sync">Keep in sync</label>
      <input
        id="drive-sync"
        type="checkbox"
        role="switch"
        class="size-5 accent-action"
        checked={syncing}
        disabled={busy === 'keep-in-sync'}
        onchange={toggle}
      />
    </div>
    <p class="text-small text-ink-2">
      {#if syncing}
        New and changed files in Google Drive appear here within about a minute. A file deleted in
        Google Drive is not deleted here.
      {:else}
        Turn it on to copy new and changed files from Google Drive as they appear.
      {/if}
    </p>
  {/if}
  {#if actions.includes('import-again')}
    <Button class="self-start" onclick={onagain}>Import again</Button>
  {/if}
</section>
