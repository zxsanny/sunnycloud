<script lang="ts">
  // The download of the whole vault as one zip: a bar for each of its two steps, then how it ended.
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Download from '@lucide/svelte/icons/download';
  import X from '@lucide/svelte/icons/x';
  import { formatBytes } from '$lib/format';
  import { Button, ProgressBar } from '$lib/ui';
  import type { ZipRun } from '$lib/vault';

  let { run, oncancel, ondismiss }: { run: ZipRun; oncancel: () => void; ondismiss: () => void } =
    $props();

  const active = $derived(run.phase === 'looking' || run.phase === 'running');
  const files = (count: number) => `${count} ${count === 1 ? 'file' : 'files'}`;
  const percent = (done: number, all: number) => (all === 0 ? 100 : (done / all) * 100);
</script>

<li class="flex flex-col gap-3 px-4 py-3">
  <div class="flex items-center gap-2">
    {#if run.phase === 'failed'}
      <CircleAlert class="size-4 flex-none text-danger" aria-hidden="true" />
    {:else if run.phase === 'saved'}
      <CircleCheck class="size-4 flex-none text-success" aria-hidden="true" />
    {:else}
      <Download class="size-4 flex-none text-ink-2" aria-hidden="true" />
    {/if}
    <span class="min-w-0 flex-1 truncate text-row" title={run.name}>{run.name}</span>
    {#if active}
      <Button size="sm" variant="ghost" aria-label="Cancel {run.name}" onclick={oncancel}
        >Cancel</Button
      >
    {:else}
      <Button size="sm" variant="ghost" aria-label="Dismiss {run.name}" onclick={ondismiss}
        ><X class="size-4" aria-hidden="true" /></Button
      >
    {/if}
  </div>
  {#if run.phase === 'looking'}
    <p class="text-small text-ink-2">Looking through the vault · {files(run.files)} found</p>
  {:else if run.phase === 'running'}
    <div class="flex flex-col gap-1.5">
      <p class="flex justify-between gap-2 text-small">
        <span class="font-semibold">Downloading</span>
        <span class="text-ink-2">{formatBytes(run.bytesDone)} of {formatBytes(run.size)}</span>
      </p>
      <ProgressBar label="Downloading {run.name}" value={percent(run.bytesDone, run.size)} />
    </div>
    <div class="flex flex-col gap-1.5">
      <p class="flex justify-between gap-2 text-small">
        <span class="font-semibold">Zipping</span>
        <span class="text-ink-2">{run.filesDone} of {files(run.files)}</span>
      </p>
      <ProgressBar label="Zipping {run.name}" value={percent(run.filesDone, run.files)} />
    </div>
  {/if}
  {#if active}
    <p class="text-small text-ink-2">Keep this page open until it is saved.</p>
  {/if}
  <!-- Always there, so that a screen reader hears how it ended. -->
  <div role="status" class="flex flex-col gap-2 text-small">
    {#if run.phase === 'saved'}
      <p class="text-ink-2">
        Saved · {files(run.filesDone)}{run.leftOut.length > 0
          ? `, ${run.leftOut.length} left out`
          : ''}
      </p>
    {:else if run.phase === 'failed'}
      <p class="font-semibold text-danger">Not saved: {run.error}</p>
    {/if}
  </div>
  {#if !active && run.phase === 'saved' && run.leftOut.length > 0}
    <ul class="flex flex-col gap-1 text-small" aria-label="Left out of the zip">
      {#each run.leftOut as { path, reason }, at (at)}
        <li class="wrap-anywhere"><strong class="font-bold">{path}</strong>: {reason}</li>
      {/each}
    </ul>
  {/if}
</li>
