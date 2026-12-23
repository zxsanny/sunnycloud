<script lang="ts">
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Download from '@lucide/svelte/icons/download';
  import X from '@lucide/svelte/icons/x';
  import { untrack } from 'svelte';
  import type { NodeView } from '$lib/api';
  import {
    contentUrl,
    folderStore,
    isOffline,
    lightboxSource,
    noticeIfOffline,
    OFFLINE_TEXT,
  } from '$lib/files';
  import { modalDialog } from '$lib/ui';

  /**
   * `shareId`: the share that gives access to the file, when it is not one of the open folder. `sequence`: the files
   * the arrows step through, in listing order (AZ-4701); `onshow` shows another one of them, `onmore` asks for the
   * next page when the last loaded one is near. Without a sequence there are no arrows.
   */
  let {
    node,
    onclose,
    shareId = folderStore.shareId,
    sequence = [],
    onshow,
    onmore,
  }: {
    node: NodeView;
    onclose: () => void;
    shareId?: string | null;
    sequence?: NodeView[];
    onshow?: (node: NodeView) => void;
    onmore?: () => void;
  } = $props();

  const at = $derived(sequence.findIndex((item) => item.node_id === node.node_id));
  const previous = $derived(at > 0 ? (sequence[at - 1] ?? null) : null);
  const next = $derived(at >= 0 ? (sequence[at + 1] ?? null) : null);
  const stepping = $derived(at >= 0 && sequence.length > 1);
  $effect(() => {
    if (at >= 0 && at >= sequence.length - 2) untrack(() => onmore?.());
  });

  const ARROW =
    'fixed top-1/2 z-50 grid size-11 -translate-y-1/2 place-items-center rounded-full bg-raised text-ink shadow-popup hover:bg-hover disabled:invisible';

  function show(item: NodeView | null) {
    if (item) onshow?.(item);
  }

  function onkeydown(event: KeyboardEvent) {
    // A focused video seeks with these keys.
    if (event.target instanceof HTMLVideoElement || event.altKey || event.ctrlKey || event.metaKey)
      return;
    if (event.key === 'ArrowLeft') show(previous);
    else if (event.key === 'ArrowRight') show(next);
    else return;
    event.preventDefault();
  }

  const source = $derived(lightboxSource(node, folderStore.thumbOf(node, shareId), shareId));
  // How many of a video's addresses the browser could not play.
  let failed = $state(0);
  // Another file starts with its first address again.
  let offline = $state(false);
  $effect(() => {
    void node.node_id;
    failed = 0;
    offline = false;
  });

  async function lookWhy() {
    const shown = node.node_id;
    const isOff = await isOffline(shown, shareId);
    if (node.node_id === shown) offline = isOff;
  }
  const videoUrl = $derived(source.kind === 'video' ? source.urls[failed] : undefined);
</script>

<!-- On the window: an arrow button that reached an end is disabled and drops the focus out of the dialog. -->
<svelte:window {onkeydown} />

<div class="fixed inset-0 z-40 grid place-items-center bg-overlay p-4" role="presentation">
  <div
    class="flex max-h-full w-full max-w-[960px] flex-col gap-3 rounded-dialog bg-raised p-4 shadow-popup"
    role="dialog"
    aria-modal="true"
    aria-label={node.name}
    tabindex="-1"
    {@attach modalDialog(() => onclose())}
  >
    <header class="flex items-center gap-2">
      <h2 class="min-w-0 flex-1 truncate text-h3" title={node.name}>{node.name}</h2>
      <a
        class="inline-flex h-8 items-center gap-1.5 rounded-control px-3 text-small font-[650] text-ink hover:bg-hover"
        href={contentUrl(node.node_id, shareId)}
        download={node.name}
        onclick={() => void noticeIfOffline(node.node_id, shareId, node.name)}
      >
        <Download class="size-4" aria-hidden="true" />Download
      </a>
      <button
        type="button"
        data-autofocus
        class="grid size-8 place-items-center rounded-control text-ink-2 hover:bg-hover"
        aria-label="Close"
        onclick={onclose}
      >
        <X class="size-4" aria-hidden="true" />
      </button>
    </header>
    {#if offline}
      <p class="py-10 text-center text-small text-ink-2" role="status">
        This file cannot be shown now. {OFFLINE_TEXT}
      </p>
    {:else if source.kind === 'none'}
      <p class="py-10 text-center text-small text-ink-2">
        No preview is available for this file. Download it to open it.
      </p>
    {:else if source.kind === 'video'}
      {#if videoUrl}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          class="max-h-[70vh] w-full rounded-card bg-black"
          src={videoUrl}
          poster={source.poster}
          controls
          playsinline
          preload="metadata"
          onerror={() => {
            failed += 1;
            void lookWhy();
          }}
        ></video>
      {:else}
        <p class="py-10 text-center text-small text-ink-2">
          This video cannot be played here yet. It may still be converting: open it again in a few
          minutes, or download it.
        </p>
      {/if}
    {:else}
      <img
        class="max-h-[70vh] w-full rounded-card object-contain"
        src={source.url}
        alt={node.name}
        onerror={() => {
          if (shareId !== null) folderStore.previewMissing(node);
          void lookWhy();
        }}
      />
    {/if}
    <!-- Fixed to the window's edges, inside the dialog so that its focus trap keeps them. -->
    {#if stepping}
      <button
        type="button"
        class="{ARROW} left-2"
        aria-label="Previous file"
        disabled={previous === null}
        onclick={() => show(previous)}
      >
        <ChevronLeft class="size-6" aria-hidden="true" />
      </button>
      <button
        type="button"
        class="{ARROW} right-2"
        aria-label="Next file"
        disabled={next === null}
        onclick={() => show(next)}
      >
        <ChevronRight class="size-6" aria-hidden="true" />
      </button>
    {/if}
  </div>
</div>
