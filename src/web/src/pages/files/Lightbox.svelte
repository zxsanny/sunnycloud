<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import X from '@lucide/svelte/icons/x';
  import type { NodeView } from '$lib/api';
  import { contentUrl, folderStore, lightboxSource } from '$lib/files';
  import { modalDialog } from '$lib/ui';

  /** `shareId`: the share that gives access to the file, when it is not one of the open folder. */
  let {
    node,
    onclose,
    shareId = folderStore.shareId,
  }: { node: NodeView; onclose: () => void; shareId?: string | null } = $props();

  const source = $derived(lightboxSource(node, folderStore.thumbOf(node, shareId), shareId));
  // How many of a video's addresses the browser could not play.
  let failed = $state(0);
  const videoUrl = $derived(source.kind === 'video' ? source.urls[failed] : undefined);
</script>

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
    {#if source.kind === 'none'}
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
          onerror={() => (failed += 1)}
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
        }}
      />
    {/if}
  </div>
</div>
