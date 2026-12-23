<script lang="ts">
  import FileIcon from '@lucide/svelte/icons/file';
  import Folder from '@lucide/svelte/icons/folder';
  import Lock from '@lucide/svelte/icons/lock';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import { onMount } from 'svelte';
  import type { TrashItem } from '$lib/api';
  import { folderHref, vaultHref } from '$lib/files';
  import { formatBytes, formatDate } from '$lib/format';
  import { trash } from '$lib/trash';
  import { Banner, Button, EmptyState } from '$lib/ui';
  import AppShell from './AppShell.svelte';
  import SkeletonRow from './files/SkeletonRow.svelte';

  /** The row whose "Delete forever" waits for a second click, or the whole trash. */
  let confirming = $state<string | 'all' | null>(null);
  let busy = $state<string | 'all' | null>(null);
  /** What the last action did, or why it did not, in words; `href` leads to where a restored item is now. */
  let outcome = $state<{ ok: boolean; text: string; href?: string } | null>(null);
  /** Per row: why its action did not work. */
  let refusals = $state<Record<string, string>>({});

  onMount(() => {
    void trash.load();
  });

  const nounOf = (item: TrashItem) => (item.vault ? 'vault' : item.kind);

  async function restore(item: TrashItem) {
    busy = item.node_id;
    outcome = null;
    refusals = Object.fromEntries(Object.entries(refusals).filter(([id]) => id !== item.node_id));
    const result = await trash.restore(item.node_id);
    busy = null;
    if (result.ok) {
      const into = result.value.placement === 'restored' ? ' to the folder "Restored"' : '';
      outcome = item.vault
        ? { ok: true, text: 'The vault is back.', href: vaultHref(item.node_id) }
        : {
            ok: true,
            text: `"${result.value.name}" is back${into}.`,
            href: folderHref(result.value.parent_id),
          };
      return;
    }
    refusals = {
      ...refusals,
      [item.node_id]:
        result.error.code === 'quota_exceeded'
          ? 'Not enough free storage to restore it.'
          : result.error.code === 'not_found'
            ? 'It can no longer be restored.'
            : 'It could not be restored. Try again.',
    };
  }

  async function erase(item: TrashItem) {
    busy = item.node_id;
    outcome = null;
    const result = await trash.erase(item.node_id);
    busy = null;
    confirming = null;
    if (!result.ok) {
      refusals = { ...refusals, [item.node_id]: 'It could not be deleted. Try again.' };
    }
  }

  async function empty() {
    busy = 'all';
    outcome = null;
    const result = await trash.empty();
    busy = null;
    confirming = null;
    outcome = result.ok
      ? {
          ok: true,
          text: `${result.value} ${result.value === 1 ? 'item' : 'items'} deleted for good.`,
        }
      : { ok: false, text: 'The trash could not be emptied. Try again.' };
  }
</script>

<AppShell>
  <div class="flex flex-col gap-5">
    <div class="flex flex-wrap items-end justify-between gap-3">
      <div class="flex flex-col gap-1">
        <h1 class="text-h1">Trash</h1>
        <p class="text-small text-ink-2">
          What you deleted, until the date shown. A folder comes back with everything that was in
          it. Items here use no storage of yours.
        </p>
      </div>
      {#if trash.items.length > 0}
        {#if confirming === 'all'}
          <div class="flex items-center gap-2" role="group" aria-label="Confirm emptying the trash">
            <span class="text-small text-ink-2">Delete everything here for good?</span>
            <Button variant="danger" size="sm" loading={busy === 'all'} onclick={empty}
              >Empty trash</Button
            >
            <Button
              variant="ghost"
              size="sm"
              disabled={busy === 'all'}
              onclick={() => (confirming = null)}>Cancel</Button
            >
          </div>
        {:else}
          <Button variant="danger-ghost" size="sm" onclick={() => (confirming = 'all')}>
            <Trash2 class="size-4" aria-hidden="true" />Empty trash
          </Button>
        {/if}
      {/if}
    </div>

    {#if outcome}
      <Banner variant={outcome.ok ? 'success' : 'danger'}>
        {outcome.text}
        {#snippet action()}
          {#if outcome?.href}<a class="text-link underline" href={outcome.href}>Open</a>{/if}
        {/snippet}
      </Banner>
    {/if}

    {#if trash.status === 'failed'}
      <Banner variant="danger">
        <strong class="font-bold">The trash could not be loaded.</strong>
        {#snippet action()}
          <Button size="sm" onclick={() => trash.load()}>Retry</Button>
        {/snippet}
      </Banner>
    {:else if trash.status === 'loading'}
      <div aria-busy="true" aria-label="Loading the trash">
        <table class="w-full table-fixed border-collapse">
          <tbody>
            {#each [1, 2, 3] as row (row)}
              <SkeletonRow />
            {/each}
          </tbody>
        </table>
      </div>
    {:else if trash.items.length === 0}
      <div class="rounded-card border border-line bg-raised">
        <EmptyState title="The trash is empty">
          When you delete a file or folder, it waits here for a while before it is gone.
        </EmptyState>
      </div>
    {:else}
      <table class="w-full table-fixed border-collapse text-left" aria-label="Trash">
        <thead class="text-label text-ink-2 uppercase">
          <tr class="border-b border-line">
            <th class="px-2 py-2 font-bold" scope="col">Name</th>
            <th class="hidden w-24 px-2 py-2 text-right font-bold sm:table-cell" scope="col"
              >Size</th
            >
            <th class="hidden w-32 px-2 py-2 font-bold md:table-cell" scope="col">Deleted</th>
            <th class="hidden w-32 px-2 py-2 font-bold md:table-cell" scope="col">Gone after</th>
            <th class="w-64 px-2 py-2" scope="col"><span class="sr-only">Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {#each trash.items as item (item.node_id)}
            {@const refusal = refusals[item.node_id]}
            <tr class="h-[52px] border-b border-line hover:bg-hover" aria-label={item.name}>
              <td class="px-2">
                <div class="flex min-w-0 items-center gap-3">
                  <span
                    class="grid size-10 flex-none place-items-center rounded-card bg-sunken text-ink-3"
                  >
                    {#if item.vault}
                      <Lock class="size-1/2 text-action" aria-label="Vault" />
                    {:else if item.kind === 'folder'}
                      <Folder class="size-1/2 text-action" aria-label="Folder" />
                    {:else}
                      <FileIcon class="size-1/2" aria-label="File" />
                    {/if}
                  </span>
                  <div class="flex min-w-0 flex-col text-row">
                    <span class="truncate font-medium text-ink" title={item.name}>{item.name}</span>
                    {#if refusal}
                      <span class="truncate text-small font-semibold text-danger" role="alert"
                        >{refusal}</span
                      >
                    {:else if item.vault}
                      <span class="truncate text-small text-ink-2"
                        >A vault, with everything in it</span
                      >
                    {:else}
                      <span class="truncate text-small text-ink-2 md:hidden"
                        >Gone after {formatDate(item.restorable_until)}</span
                      >
                    {/if}
                  </div>
                </div>
              </td>
              <td class="hidden px-2 text-right text-small text-ink-2 sm:table-cell"
                >{item.size === null ? '' : formatBytes(item.size)}</td
              >
              <td class="hidden px-2 text-small text-ink-2 md:table-cell"
                >{formatDate(item.deleted_at)}</td
              >
              <td class="hidden px-2 text-small text-ink-2 md:table-cell"
                >{formatDate(item.restorable_until)}</td
              >
              <td class="px-2">
                {#if confirming === item.node_id}
                  <div
                    class="flex items-center justify-end gap-2"
                    role="group"
                    aria-label="Confirm deleting {item.name} for good"
                  >
                    {#if item.vault}
                      <span class="text-small text-danger">Its files cannot be recovered.</span>
                    {/if}
                    <Button
                      variant="danger"
                      size="sm"
                      loading={busy === item.node_id}
                      onclick={() => erase(item)}>Delete for good</Button
                    >
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={busy === item.node_id}
                      onclick={() => (confirming = null)}>Cancel</Button
                    >
                  </div>
                {:else}
                  <div class="flex items-center justify-end gap-2">
                    <Button
                      size="sm"
                      loading={busy === item.node_id}
                      disabled={busy !== null && busy !== item.node_id}
                      aria-label="Restore {item.name}"
                      onclick={() => restore(item)}
                    >
                      <RotateCcw class="size-4" aria-hidden="true" />Restore
                    </Button>
                    <Button
                      variant="danger-ghost"
                      size="sm"
                      disabled={busy !== null}
                      aria-label="Delete {item.name} forever"
                      title="Delete this {nounOf(item)} for good"
                      onclick={() => (confirming = item.node_id)}
                    >
                      Delete forever
                    </Button>
                  </div>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if trash.next !== null}
        <div><Button size="sm" onclick={() => trash.more()}>Show more</Button></div>
      {/if}
    {/if}
  </div>
</AppShell>
