<script lang="ts">
  // What goes into the vault and out of it, in the panel at the bottom right of the page.
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Download from '@lucide/svelte/icons/download';
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';
  import { Button, ProgressBar } from '$lib/ui';
  import { vault, type VaultJob } from '$lib/vault';
  import ZipProgress from './ZipProgress.svelte';

  /** More rows than this say nothing new: the rest is a number. */
  const SHOWN = 5;

  const active = $derived(vault.jobs.filter((job) => job.state !== 'failed'));
  const failed = $derived(vault.jobs.filter((job) => job.state === 'failed'));
  const running = $derived(active.length + (vault.zip.active ? 1 : 0));

  const WORDS = {
    waiting: 'Waiting',
    encrypting: 'Encrypting',
    sending: 'Sending',
    decrypting: 'Downloading and decrypting',
    failed: '',
  } satisfies Record<VaultJob['state'], string>;
</script>

{#if vault.jobs.length > 0 || vault.zip.run}
  <aside
    class="rounded-t-card border border-line bg-raised shadow-popup md:rounded-card"
    aria-labelledby="vault-jobs-h"
  >
    <header class="flex h-12 items-center gap-2 border-b border-line px-4">
      <h2 id="vault-jobs-h" class="flex-1 text-h3">
        Transfers
        {#if running > 0}<span class="text-small text-ink-2">· {running} active</span>{/if}
      </h2>
    </header>
    <ul class="flex max-h-80 flex-col divide-y divide-line overflow-auto">
      {#if vault.zip.run}
        <ZipProgress
          run={vault.zip.run}
          oncancel={() => void vault.zip.cancel()}
          ondismiss={() => vault.zip.dismiss()}
        />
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
      {#each active.slice(0, SHOWN) as job (job.id)}
        <li class="flex flex-col gap-2 px-4 py-3">
          <div class="flex items-center gap-2">
            {#if job.direction === 'in'}
              <Upload class="size-4 flex-none text-ink-2" aria-hidden="true" />
            {:else}
              <Download class="size-4 flex-none text-ink-2" aria-hidden="true" />
            {/if}
            <span class="min-w-0 flex-1 truncate text-row" title={job.name}>{job.name}</span>
            {#if job.state === 'waiting' || job.state === 'sending'}
              <Button size="sm" variant="ghost" onclick={() => vault.cancel(job.id)}>Cancel</Button>
            {/if}
          </div>
          <p class="text-small text-ink-2">{WORDS[job.state]}</p>
          <ProgressBar
            label="{WORDS[job.state]} {job.name}"
            value={job.size === 0 ? 100 : (vault.bytesDone(job) / job.size) * 100}
          />
        </li>
      {/each}
      {#if active.length > SHOWN}
        <li class="px-4 py-3 text-small text-ink-2">{active.length - SHOWN} more</li>
      {/if}
    </ul>
  </aside>
{/if}
