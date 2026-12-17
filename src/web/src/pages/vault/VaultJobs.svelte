<script lang="ts">
  import X from '@lucide/svelte/icons/x';
  import { Banner, Button, ProgressBar } from '$lib/ui';
  import { vault, type VaultJob } from '$lib/vault';

  const active = $derived(vault.jobs.filter((job) => job.state !== 'failed'));
  const failed = $derived(vault.jobs.filter((job) => job.state === 'failed'));

  const WORDS = {
    waiting: 'Waiting',
    encrypting: 'Encrypting',
    sending: 'Sending',
    decrypting: 'Downloading and decrypting',
    failed: '',
  } satisfies Record<VaultJob['state'], string>;
</script>

{#each failed as job (job.id)}
  <Banner variant="warning">
    <strong class="font-bold"
      >{job.name} was not {job.direction === 'in' ? 'added' : 'downloaded'}.</strong
    >
    {job.error}
    {#snippet action()}
      <button
        type="button"
        class="grid size-8 place-items-center rounded-control hover:bg-hover"
        aria-label="Dismiss the message about {job.name}"
        onclick={() => vault.dismiss(job.id)}><X class="size-4" aria-hidden="true" /></button
      >
    {/snippet}
  </Banner>
{/each}
{#if active.length > 0}
  <ul
    class="flex flex-col gap-3 rounded-card border border-line bg-raised p-4"
    aria-label="In progress"
  >
    {#each active.slice(0, 5) as job (job.id)}
      <li class="flex items-center gap-3">
        <div class="min-w-0 flex-1">
          <p class="flex gap-2">
            <span class="truncate text-row">{job.name}</span>
            <span class="flex-none text-small text-ink-2">{WORDS[job.state]}</span>
          </p>
          <ProgressBar
            class="mt-1"
            label="{WORDS[job.state]} {job.name}"
            value={job.size === 0 ? 100 : (vault.bytesDone(job) / job.size) * 100}
          />
        </div>
        {#if job.state === 'waiting' || job.state === 'sending'}
          <Button size="sm" variant="ghost" onclick={() => vault.cancel(job.id)}>Cancel</Button>
        {/if}
      </li>
    {/each}
    {#if active.length > 5}
      <li class="text-small text-ink-2">{active.length - 5} more</li>
    {/if}
  </ul>
{/if}
