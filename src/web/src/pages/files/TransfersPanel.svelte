<script lang="ts">
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Download from '@lucide/svelte/icons/download';
  import Pause from '@lucide/svelte/icons/pause';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Upload from '@lucide/svelte/icons/upload';
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import X from '@lucide/svelte/icons/x';
  import { formatBytes } from '$lib/format';
  import { LEFT_OUT_TEXT, transfer, type JobProgress } from '$lib/transfer';
  import { Button, CopyButton, ProgressBar } from '$lib/ui';

  /** Opens the file picker of the page for the stopped upload with this id; a page without a picker has none. */
  let { onselect }: { onselect?: (id: string) => void } = $props();

  const active = $derived(
    transfer.jobs.filter(
      (j) => j.state === 'queued' || j.state === 'running' || j.state === 'committing',
    ).length,
  );
  const percent = (job: JobProgress) =>
    job.size === 0
      ? job.state === 'done'
        ? 100
        : 0
      : Math.min(100, Math.round((job.bytesDone / job.size) * 100));
  const cancellable = (job: JobProgress) =>
    job.state === 'queued' || job.state === 'running' || job.state === 'stopped';
  const finished = (job: JobProgress) =>
    job.state === 'done' || job.state === 'failed' || job.state === 'cancelled';
  /** A selection of several files: its progress is a count of files ("92 of 148"). */
  const countPercent = (files: { done: number; total: number }) =>
    files.total === 0 ? 100 : Math.min(100, Math.round((files.done / files.total) * 100));
  const fileCount = (files: { done: number; total: number }) =>
    `${files.done} of ${files.total} ${files.total === 1 ? 'file' : 'files'} uploaded`;
</script>

{#if transfer.jobs.length > 0}
  <aside
    class="rounded-t-card border border-line bg-raised shadow-popup md:rounded-card"
    aria-labelledby="transfers-h"
  >
    <header class="flex h-12 items-center gap-2 border-b border-line px-4">
      <h2 id="transfers-h" class="flex-1 text-h3">
        Transfers <span class="text-small text-ink-2">· {active} active</span>
      </h2>
      {#if transfer.jobs.some(finished)}
        <Button
          variant="ghost"
          size="sm"
          onclick={() => transfer.jobs.filter(finished).forEach((j) => transfer.dismiss(j.id))}
        >
          Clear finished
        </Button>
      {/if}
    </header>
    <ul class="flex max-h-80 flex-col divide-y divide-line overflow-auto">
      {#each transfer.jobs as job (job.id)}
        <li class="flex flex-col gap-2 px-4 py-3">
          <div class="flex items-center gap-2">
            {#if job.state === 'failed'}
              <CircleAlert class="size-4 flex-none text-danger" aria-hidden="true" />
            {:else if job.direction === 'download' && job.state !== 'done'}
              <Download class="size-4 flex-none text-ink-2" aria-hidden="true" />
            {:else if job.state === 'done'}
              <CircleCheck class="size-4 flex-none text-success" aria-hidden="true" />
            {:else if job.state === 'stopped'}
              <Pause class="size-4 flex-none text-warning" aria-hidden="true" />
            {:else}
              <Upload class="size-4 flex-none text-ink-2" aria-hidden="true" />
            {/if}
            <span class="min-w-0 flex-1 truncate text-row" title={job.name}>{job.name}</span>
            {#if job.outcome?.kind === 'VerifiedSaved'}
              <span class="inline-flex items-center gap-1 text-small font-semibold text-success">
                <ShieldCheck class="size-4" aria-hidden="true" />Verified
              </span>
            {:else if job.outcome?.kind === 'SavedUnverified'}
              <span class="inline-flex items-center gap-1 text-small font-semibold text-warning">
                <TriangleAlert class="size-4" aria-hidden="true" />Not verified
              </span>
            {:else if job.outcome?.kind === 'SavedPartly'}
              <span class="inline-flex items-center gap-1 text-small font-semibold text-warning">
                <TriangleAlert class="size-4" aria-hidden="true" />Not complete
              </span>
            {/if}
            {#if job.files && !finished(job)}
              <span class="flex-none text-small text-ink-2"
                >{job.files.done} of {job.files.total}</span
              >
            {/if}
            {#if job.state === 'stopped' && onselect}
              <Button
                variant="secondary"
                size="sm"
                aria-label="Select file for {job.name}"
                aria-describedby="target-{job.id}"
                onclick={() => onselect(job.id)}
              >
                Select file
              </Button>
            {/if}
            {#if job.direction === 'download' && job.state === 'running' && job.phase !== null}
              <Button
                variant="ghost"
                size="sm"
                aria-label="Cancel {job.name}"
                onclick={() => transfer.cancelDownload(job.id)}
              >
                <X class="size-4" aria-hidden="true" />
              </Button>
            {/if}
            {#if job.direction === 'upload' && cancellable(job)}
              <Button
                variant="ghost"
                size="sm"
                aria-label="Cancel {job.name}"
                onclick={() => transfer.cancelUpload(job.id)}
              >
                <X class="size-4" aria-hidden="true" />
              </Button>
            {/if}
            {#if job.state === 'failed' && job.direction === 'upload' && !job.files}
              <Button
                variant="ghost"
                size="sm"
                aria-label="Retry {job.name}"
                onclick={() => transfer.retryUpload(job.id)}
              >
                <RotateCcw class="size-4" aria-hidden="true" />Retry
              </Button>
            {/if}
            {#if finished(job)}
              <Button
                variant="ghost"
                size="sm"
                aria-label="Dismiss {job.name}"
                onclick={() => transfer.dismiss(job.id)}
              >
                <X class="size-4" aria-hidden="true" />
              </Button>
            {/if}
          </div>
          {#if job.direction === 'download'}
            {#if job.state === 'running' && job.phase === 'preparing'}
              <p class="text-small text-ink-2">Reading the folders</p>
            {:else if job.state === 'running'}
              <ProgressBar value={percent(job)} label="{job.name} downloaded" />
              <p class="text-small text-ink-2">
                {formatBytes(job.bytesDone)} of {formatBytes(job.size)}
              </p>
            {:else if job.outcome?.kind === 'VerifiedSaved' || job.outcome?.kind === 'SavedPartly'}
              <p class="text-small text-ink-2">{job.note}</p>
            {:else if job.outcome?.kind === 'SavedUnverified'}
              <p class="text-small text-ink-2">
                {job.note}
                {#if job.outcome.serverHash}Compare its hash:{/if}
              </p>
              {#if job.outcome.serverHash}
                <p class="flex items-center gap-2">
                  <span
                    class="min-w-0 flex-1 truncate font-code text-small"
                    title={job.outcome.serverHash}
                  >
                    {job.outcome.serverHash}
                  </span>
                  <CopyButton text={job.outcome.serverHash} label="Copy file hash" />
                </p>
              {/if}
            {:else if job.state === 'failed'}
              <p class="text-small font-semibold text-danger">{job.errorText}</p>
            {:else if job.state === 'cancelled'}
              <p class="text-small text-ink-2">Cancelled</p>
            {/if}
            {#if job.leftOut}
              <ul
                class="flex max-h-40 flex-col gap-1 overflow-auto text-small text-ink-2"
                aria-label="Not in {job.name}"
              >
                {#each job.leftOut as { path, reason } (path)}
                  <li class="break-words">
                    <span class="font-semibold text-ink">{path}</span>
                    {LEFT_OUT_TEXT[reason]}
                  </li>
                {/each}
              </ul>
            {/if}
          {:else if job.files}
            {#if job.state === 'running'}
              <ProgressBar value={countPercent(job.files)} label="{job.name} uploaded" />
            {:else if job.state === 'queued'}
              <p class="text-small text-ink-2">Waiting</p>
            {:else if job.state === 'failed'}
              <!-- The selection's own sentence: the error that stopped it, or how many of its files were refused. -->
              <p class="text-small font-semibold text-danger">{job.errorText}</p>
              <p class="text-small text-ink-2">
                {fileCount(job.files)} · {job.files.total - job.files.done} not uploaded
              </p>
            {:else if job.state === 'cancelled'}
              <p class="text-small text-ink-2">Cancelled · {fileCount(job.files)}</p>
            {:else}
              <p class="text-small text-ink-2">{fileCount(job.files)}</p>
            {/if}
          {:else if job.state === 'running' || job.state === 'committing'}
            <ProgressBar value={percent(job)} label="{job.name} uploaded" />
            <p class="text-small text-ink-2">
              {#if job.state === 'committing'}
                Waiting to be saved
              {:else if job.phase === 'preparing'}
                Preparing · {formatBytes(job.bytesDone)} of {formatBytes(job.size)} read
              {:else if job.lanes > 0}
                {formatBytes(job.bytesDone)} of {formatBytes(job.size)} · {job.lanes}
                {job.lanes === 1 ? 'lane' : 'lanes'}
              {:else}
                {formatBytes(job.bytesDone)} of {formatBytes(job.size)}
              {/if}
            </p>
            {#if job.note}
              <p class="text-small text-ink-2">{job.note}</p>
            {/if}
          {:else if job.state === 'stopped'}
            <p class="text-small text-ink-2">{job.errorText}</p>
            <!-- Two stopped uploads can have one name: the size and the target tell them apart. -->
            <p id="target-{job.id}" class="text-small text-ink-2">
              {formatBytes(job.size)}, goes to {job.shareId
                ? 'a folder shared with you'
                : 'your own files'}
            </p>
          {:else if job.state === 'queued'}
            <p class="text-small text-ink-2">Waiting</p>
          {:else if job.state === 'failed'}
            <p class="text-small font-semibold text-danger">Not uploaded: {job.errorText}</p>
          {:else if job.state === 'cancelled'}
            <p class="text-small text-ink-2">Cancelled</p>
          {/if}
        </li>
      {/each}
    </ul>
  </aside>
{/if}
