<script lang="ts">
  import { onMount } from 'svelte';
  import type { ReceivedShare } from '$lib/api';
  import { folderStore, isZip, opensInEditor } from '$lib/files';
  import { formatDate } from '$lib/format';
  import { ACCESS_TEXT, receivedShares } from '$lib/shares';
  import { Banner, Button, EmptyState } from '$lib/ui';
  import AppShell from './AppShell.svelte';
  import Lightbox from './files/Lightbox.svelte';
  import NameLink from './files/NameLink.svelte';
  import { rowRefusals } from './files/refusals.svelte';
  import RowActions from './files/RowActions.svelte';
  import SkeletonRow from './files/SkeletonRow.svelte';
  import FileEditor from './files/FileEditor.svelte';
  import Thumb from './files/Thumb.svelte';
  import TransfersPanel from './files/TransfersPanel.svelte';
  import VersionsDialog from './files/VersionsDialog.svelte';

  let opened = $state<ReceivedShare | null>(null);
  let editing = $state<ReceivedShare | null>(null);
  let versionsOf = $state<ReceivedShare | null>(null);

  function open(share: ReceivedShare) {
    if (opensInEditor(share.item) || isZip(share.item)) editing = share;
    else opened = share;
  }

  async function load() {
    await receivedShares.load();
    folderStore.retryPreviews(receivedShares.items.map((share) => share.item));
  }

  onMount(() => {
    rowRefusals.clear();
    void load();
  });
</script>

<AppShell>
  <div class="flex flex-col gap-5">
    <div class="flex flex-col gap-1">
      <h1 class="text-h1">Shared with me</h1>
      <p class="text-small text-ink-2">
        Files and folders of other people that you can open. They stay with their owner and use no
        storage of yours.
      </p>
    </div>

    {#if receivedShares.status === 'failed'}
      <Banner variant="danger">
        <strong class="font-bold">The list could not be loaded.</strong>
        {#snippet action()}
          <Button size="sm" onclick={load}>Retry</Button>
        {/snippet}
      </Banner>
    {:else if receivedShares.status === 'loading'}
      <div aria-busy="true" aria-label="Loading the list">
        <table class="w-full table-fixed border-collapse">
          <tbody>
            {#each [1, 2, 3] as row (row)}
              <SkeletonRow />
            {/each}
          </tbody>
        </table>
      </div>
    {:else if receivedShares.items.length === 0}
      <div class="rounded-card border border-line bg-raised">
        <EmptyState title="Nothing is shared with you">
          When somebody on this server shares a file or folder with you, it appears here.
        </EmptyState>
      </div>
    {:else}
      <table class="w-full table-fixed border-collapse text-left">
        <thead class="text-label text-ink-2 uppercase">
          <tr class="border-b border-line">
            <th class="px-2 py-2 font-bold" scope="col">Name</th>
            <th class="hidden w-44 px-2 py-2 font-bold sm:table-cell" scope="col">Shared by</th>
            <th class="hidden w-28 px-2 py-2 font-bold sm:table-cell" scope="col">Access</th>
            <th class="hidden w-32 px-2 py-2 font-bold md:table-cell" scope="col">Since</th>
            <th class="w-14 px-2 py-2" scope="col"><span class="sr-only">Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {#each receivedShares.items as share (share.share_id)}
            {@const refusal = rowRefusals.byId[share.item.node_id]}
            <tr class="h-[52px] border-b border-line hover:bg-hover">
              <td class="px-2">
                <div class="flex min-w-0 items-center gap-3">
                  <Thumb node={share.item} shareId={share.share_id} class="size-10" />
                  <div class="flex min-w-0 flex-col text-row">
                    <NameLink
                      node={share.item}
                      shareId={share.share_id}
                      onopen={() => open(share)}
                    />
                    {#if refusal}
                      <span
                        class="truncate text-small font-semibold text-danger"
                        role="alert"
                        title={refusal}>{refusal}</span
                      >
                    {:else}
                      <span class="truncate text-small text-ink-2 sm:hidden">
                        {share.owner_name} · {ACCESS_TEXT[share.role]}
                      </span>
                    {/if}
                  </div>
                </div>
              </td>
              <td
                class="hidden truncate px-2 text-small text-ink-2 sm:table-cell"
                title={share.owner_name}>{share.owner_name}</td
              >
              <td class="hidden px-2 text-small text-ink-2 sm:table-cell"
                >{ACCESS_TEXT[share.role]}</td
              >
              <td class="hidden px-2 text-small text-ink-2 md:table-cell"
                >{formatDate(share.created_at) || '–'}</td
              >
              <td class="px-2">
                <RowActions
                  node={share.item}
                  shareId={share.share_id}
                  onopen={() => open(share)}
                  onversions={() => (versionsOf = share)}
                  onleave={() => receivedShares.leave(share.share_id)}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>

  {#if opened}
    <Lightbox node={opened.item} shareId={opened.share_id} onclose={() => (opened = null)} />
  {/if}
  {#if editing}
    <FileEditor
      node={editing.item}
      shareId={editing.share_id}
      onsaved={load}
      onclose={() => (editing = null)}
    />
  {/if}
  {#if versionsOf}
    <VersionsDialog
      node={versionsOf.item}
      shareId={versionsOf.share_id}
      onrestored={load}
      onclose={() => (versionsOf = null)}
    />
  {/if}
  {#snippet panel()}
    <TransfersPanel />
  {/snippet}
</AppShell>
