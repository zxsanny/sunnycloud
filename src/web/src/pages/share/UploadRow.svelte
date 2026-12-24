<script lang="ts">
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import FileText from '@lucide/svelte/icons/file-text';
  import Pause from '@lucide/svelte/icons/pause';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import X from '@lucide/svelte/icons/x';
  import { formatBytes } from '$lib/format';
  import type { JobProgress, LinkTransfer } from '$lib/transfer';
  import { Button, ProgressBar } from '$lib/ui';

  interface Props {
    job: JobProgress;
    uploads: LinkTransfer;
    /** Opens the file picker, for a stopped upload. */
    onselect: () => void;
  }

  let { job, uploads, onselect }: Props = $props();

  const sending = $derived(job.state === 'running' || job.state === 'committing');
  const percent = $derived(job.size === 0 ? 0 : (job.bytesDone / job.size) * 100);
  const line = $derived(
    job.state === 'done'
      ? `Received · ${formatBytes(job.size)}`
      : job.state === 'failed'
        ? `Not sent: ${job.errorText}`
        : job.state === 'stopped'
          ? job.errorText
          : job.state === 'cancelled'
            ? 'Cancelled'
            : job.state === 'queued'
              ? (job.note ?? 'Waiting')
              : job.note !== undefined
                ? job.note
                : job.phase === 'preparing'
                  ? `Preparing · ${formatBytes(job.bytesDone)} of ${formatBytes(job.size)} read`
                  : `${formatBytes(job.bytesDone)} of ${formatBytes(job.size)}`,
  );
</script>

<li class="flex flex-col gap-2 px-4 py-3">
  <div class="flex flex-wrap items-center gap-2">
    {#if job.state === 'done'}
      <CircleCheck class="size-4 flex-none text-success" aria-hidden="true" />
    {:else if job.state === 'failed'}
      <CircleAlert class="size-4 flex-none text-danger" aria-hidden="true" />
    {:else if job.state === 'stopped'}
      <Pause class="size-4 flex-none text-warning" aria-hidden="true" />
    {:else}
      <FileText class="size-4 flex-none text-ink-2" aria-hidden="true" />
    {/if}
    <span class="min-w-0 flex-1 truncate text-row" title={job.name}>{job.name}</span>
    {#if job.state === 'failed'}
      <Button
        size="sm"
        aria-label="Try again: {job.name}"
        onclick={() => uploads.retryUpload(job.id)}
      >
        <RotateCcw class="size-4" aria-hidden="true" />Try again
      </Button>
    {:else if job.state === 'stopped'}
      <Button size="sm" aria-label="Choose {job.name} again" onclick={onselect}>Choose file</Button>
    {/if}
    {#if job.state === 'queued' || job.state === 'running' || job.state === 'stopped'}
      <Button
        variant="ghost"
        size="sm"
        aria-label="Cancel {job.name}"
        onclick={() => uploads.cancelUpload(job.id)}
      >
        <X class="size-4" aria-hidden="true" />
      </Button>
    {/if}
  </div>
  {#if sending}
    <ProgressBar value={percent} label="{job.name} sent" />
  {/if}
  <p
    class="text-small tabular-nums {job.state === 'failed'
      ? 'font-semibold text-danger'
      : 'text-ink-2'}"
  >
    {line}
  </p>
</li>
