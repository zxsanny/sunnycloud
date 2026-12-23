<script lang="ts">
  // What goes into the vault and out of it, in the panel at the bottom right of the page.
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Download from '@lucide/svelte/icons/download';
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';
  import { Button, ProgressBar } from '$lib/ui';
  import { vault } from '$lib/vault';
  import ZipProgress from './ZipProgress.svelte';

  /** More downloads than this say nothing new: the rest is a number. */
  const SHOWN = 5;

  const active = $derived(vault.jobs.filter((job) => job.state !== 'failed'));
  const failed = $derived(vault.jobs.filter((job) => job.state === 'failed'));
  const downloads = $derived(active.filter((job) => job.direction === 'out'));
  const { adding } = vault;
  const under = $derived(adding.done < adding.files);
  const running = $derived(active.length + (vault.zip.active ? 1 : 0));
</script>

{#if vault.jobs.length > 0 || adding.files > 0 || vault.zip.run}
  <aside
    class="rounded-t-card border border-line bg-raised shadow-popup md:rounded-card"
    aria-labelledby="vault-jobs-h"
  >
    <header class="flex h-12 items-center gap-2 border-b border-line px-4">
      <h2 id="vault-jobs-h" class="flex-1 text-h3">
        Transfers
        {#if running > 0}<span class="text-small text-ink-2">· {running} active</span>{/if}
      </h2>
      {#if failed.length > 1}
        <Button variant="ghost" size="sm" onclick={() => vault.dismissFailed()}
          >Clear messages</Button
        >
      {/if}
    </header>
    <ul class="flex max-h-80 flex-col divide-y divide-line overflow-auto">
      {#if vault.zip.run}
        <ZipProgress
          run={vault.zip.run}
          oncancel={() => void vault.zip.cancel()}
          ondismiss={() => vault.zip.dismiss()}
        />
      {/if}
      {#if adding.files > 0}
        <!-- One row for all files, so that the panel keeps its height while they come and go. -->
        <li class="flex flex-col gap-2 px-4 py-3">
          <div class="flex min-h-8 items-center gap-2">
            {#if under}
              <Upload class="size-4 flex-none text-ink-2" aria-hidden="true" />
            {:else}
              <CircleCheck class="size-4 flex-none text-success" aria-hidden="true" />
            {/if}
            <span class="min-w-0 flex-1 truncate text-row" title={adding.name}>{adding.name}</span>
            {#if under}
              <Button
                size="sm"
                variant="ghost"
                aria-label="Cancel adding {adding.name}"
                onclick={() => vault.cancelAdding()}>Cancel</Button
              >
            {:else}
              <Button
                size="sm"
                variant="ghost"
                aria-label="Dismiss {adding.name}"
                onclick={() => adding.clear()}><X class="size-4" aria-hidden="true" /></Button
              >
            {/if}
          </div>
          <ProgressBar label="Adding {adding.name}" value={under ? vault.addingPercent() : 100} />
          <p class="text-small text-ink-2">
            {under ? `${adding.done} of ${adding.files} added` : 'Added to the vault'}
          </p>
          <!-- Always there, so that a screen reader hears the end, and not every file. -->
          <span role="status" class="sr-only"
            >{under ? '' : `${adding.name} added to the vault`}</span
          >
        </li>
      {/if}
      {#each failed as job (job.id)}
        <li class="flex items-start gap-2 px-4 py-3">
          <CircleAlert class="mt-0.5 size-4 flex-none text-danger" aria-hidden="true" />
          <p class="min-w-0 flex-1 text-small wrap-anywhere" role="alert">
            <strong class="font-bold"
              >{job.name} was not {job.direction === 'in' ? 'added' : 'downloaded'}.</strong
            >
            {job.error}
          </p>
          <Button
            variant="ghost"
            size="sm"
            aria-label="Dismiss the message about {job.name}"
            onclick={() => vault.dismiss(job.id)}><X class="size-4" aria-hidden="true" /></Button
          >
        </li>
      {/each}
      {#each downloads.slice(0, SHOWN) as job (job.id)}
        <li class="flex flex-col gap-2 px-4 py-3">
          <div class="flex items-center gap-2">
            <Download class="size-4 flex-none text-ink-2" aria-hidden="true" />
            <span class="min-w-0 flex-1 truncate text-row" title={job.name}>{job.name}</span>
          </div>
          <p class="text-small text-ink-2">Downloading and decrypting</p>
          <ProgressBar
            label="Downloading and decrypting {job.name}"
            value={job.size === 0 ? 100 : (job.bytesDone / job.size) * 100}
          />
        </li>
      {/each}
      {#if downloads.length > SHOWN}
        <li class="px-4 py-3 text-small text-ink-2">{downloads.length - SHOWN} more</li>
      {/if}
    </ul>
  </aside>
{/if}
