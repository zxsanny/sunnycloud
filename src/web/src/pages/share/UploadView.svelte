<script lang="ts">
  import FolderUp from '@lucide/svelte/icons/folder-up';
  import Upload from '@lucide/svelte/icons/upload';
  import { onMount } from 'svelte';
  import type { UploadLinkOpen } from '$lib/api';
  import { formatBytes, formatDate } from '$lib/format';
  import type { LinkTransfer } from '$lib/transfer';
  import { Banner, Button } from '$lib/ui';
  import { droppedOf } from '../files/upload/dropTree';
  import UploadRow from './UploadRow.svelte';

  let { link, uploads }: { link: UploadLinkOpen; uploads: LinkTransfer } = $props();

  /** Each file has its own row; a selection far above this is more than a page can show. */
  const MAX_FILES = 1000;

  let picker = $state<HTMLInputElement | null>(null);
  let dragging = $state(false);
  let refusal = $state<string | null>(null);

  const receivedBytes = () =>
    uploads.jobs.reduce((sum, job) => sum + (job.state === 'done' ? job.size : 0), 0);
  // The page is here again after the password was asked for.
  onMount(() => uploads.unlocked());

  // What had arrived when the server gave `bytes_left` is already taken off it.
  const before = receivedBytes();
  const left = $derived(Math.max(0, link.bytes_left - (receivedBytes() - before)));
  const done = $derived(uploads.jobs.filter((job) => job.state === 'done').length);

  async function send(files: File[], folders = 0) {
    refusal = null;
    if (files.length > MAX_FILES) {
      refusal = `Send at most ${MAX_FILES} files at once.`;
      return;
    }
    const large = files.filter((file) => file.size > left);
    if (large.length > 0) {
      refusal = `Not sent, larger than the space left in this link: ${large.map((file) => file.name).join(', ')}.`;
    } else if (folders > 0) {
      refusal = 'Folders cannot be sent. Pick the files in them, or make a zip file.';
    }
    const result = await uploads.sendFiles(files.filter((file) => file.size <= left));
    if (result !== null) refusal = result;
  }

  function picked(event: Event & { currentTarget: HTMLInputElement }) {
    const files = Array.from(event.currentTarget.files ?? []);
    // The same file can be picked again.
    event.currentTarget.value = '';
    void send(files);
  }

  function dropped(event: DragEvent) {
    event.preventDefault();
    dragging = false;
    const { files, folders } = droppedOf(event.dataTransfer);
    void send(files, folders.length);
  }
</script>

<!-- A file dropped beside the box must not replace the page. -->
<svelte:window ondragover={(event) => event.preventDefault()} ondrop={dropped} />

<section
  class="flex w-full flex-col gap-5 rounded-card border border-line bg-raised p-5 shadow-card sm:p-6"
  aria-labelledby="upload-h"
>
  <div class="flex items-center gap-4">
    <span
      class="grid size-14 flex-none place-items-center rounded-full bg-action-subtle text-action"
    >
      <FolderUp class="size-7" aria-hidden="true" />
    </span>
    <div class="min-w-0">
      <h1 id="upload-h" class="text-h1 break-words">Send files to {link.name}</h1>
      <p class="text-small text-ink-2">
        {formatBytes(left)} left · Open until {formatDate(link.expires_at)}
      </p>
    </div>
  </div>

  <div
    class="flex flex-col items-center gap-3 rounded-card border-2 border-dashed px-4 py-10 text-center {dragging
      ? 'border-action bg-action-subtle'
      : 'border-line-strong'}"
    role="group"
    aria-label="Choose files"
    ondragover={() => (dragging = true)}
    ondragleave={() => (dragging = false)}
  >
    <p class="hidden text-ink-2 sm:block">Drop files here, or</p>
    <input
      bind:this={picker}
      type="file"
      multiple
      class="hidden"
      aria-label="Files to send"
      onchange={picked}
    />
    <Button variant="primary" size="lg" onclick={() => picker?.click()}>
      <Upload class="size-4" aria-hidden="true" />Choose files
    </Button>
  </div>

  {#if refusal}
    <Banner variant="warning"><span class="break-words">{refusal}</span></Banner>
  {/if}

  {#if uploads.jobs.length > 0}
    <section class="flex flex-col gap-3" aria-labelledby="sent-h">
      <h2 id="sent-h" class="text-h3">Your files</h2>
      <p class="text-small tabular-nums text-ink-2" role="status">
        {done} of {uploads.jobs.length} received
      </p>
      <ul class="divide-y divide-line rounded-card border border-line">
        {#each uploads.jobs as job (job.id)}
          <UploadRow {job} {uploads} onselect={() => picker?.click()} />
        {/each}
      </ul>
      {#if done < uploads.jobs.length}
        <p class="text-small text-ink-2">
          Keep this page open until everything is received. If it closes, open the link again and
          choose the same file: a large one continues where it stopped.
        </p>
      {/if}
    </section>
  {/if}
</section>
