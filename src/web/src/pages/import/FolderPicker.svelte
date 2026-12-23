<script lang="ts">
  // The Drive folder picker (AZ-4731): steps into the person's Drive folders like the move dialog, and ticks the
  // ones to copy. Each step is one read from the server, which asks Google with the person's own token.
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Folder from '@lucide/svelte/icons/folder';
  import { onMount } from 'svelte';
  import { api, type GoogleDriveFolder } from '$lib/api';
  import { Banner, Button, Skeleton } from '$lib/ui';
  import { isTicked, parentOf, stepBack, stepIn, toggle, type Trail } from './picker';

  interface Props {
    ticked: GoogleDriveFolder[];
    onticked: (ticked: GoogleDriveFolder[]) => void;
  }

  let { ticked, onticked }: Props = $props();

  let trail = $state<Trail>([]);
  let folders = $state<GoogleDriveFolder[]>([]);
  let status = $state<'loading' | 'ready' | 'failed'>('loading');
  let generation = 0;

  onMount(() => void load([]));

  async function load(next: Trail) {
    const run = (generation += 1);
    trail = next;
    status = 'loading';
    folders = [];
    const answer = await api.getGoogleDriveFolders(parentOf(next));
    if (run !== generation) return;
    if (!answer.ok) {
      status = 'failed';
      return;
    }
    folders = answer.value.folders;
    status = 'ready';
  }
</script>

<div class="flex flex-col gap-3" data-testid="drive-folder-picker">
  <nav aria-label="Drive folders">
    <ol class="flex min-w-0 flex-wrap items-center gap-1 text-small text-ink-2">
      <li class="flex items-center">
        {#if trail.length === 0}
          <span class="font-semibold text-ink" aria-current="location">My Drive</span>
        {:else}
          <button
            type="button"
            class="rounded-control text-link hover:underline"
            onclick={() => load(stepBack(trail, -1))}>My Drive</button
          >
        {/if}
      </li>
      {#each trail as folder, at (folder.id)}
        <li class="flex min-w-0 items-center gap-1">
          <ChevronRight class="size-4 flex-none" aria-hidden="true" />
          {#if at === trail.length - 1}
            <span
              class="truncate font-semibold text-ink"
              aria-current="location"
              title={folder.name}>{folder.name}</span
            >
          {:else}
            <button
              type="button"
              class="truncate rounded-control text-link hover:underline"
              title={folder.name}
              onclick={() => load(stepBack(trail, at))}>{folder.name}</button
            >
          {/if}
        </li>
      {/each}
    </ol>
  </nav>

  {#if status === 'failed'}
    <Banner variant="danger">
      <strong class="font-bold">Your Drive folders could not be loaded.</strong>
      {#snippet action()}
        <Button size="sm" onclick={() => load(trail)}>Retry</Button>
      {/snippet}
    </Banner>
  {:else if status === 'loading'}
    <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading your Drive folders">
      {#each [1, 2, 3] as row (row)}
        <Skeleton class="h-10 w-full" />
      {/each}
    </div>
  {:else if folders.length === 0}
    <p class="text-small text-ink-2">This folder has no folders inside.</p>
  {:else}
    <ul class="flex max-h-80 flex-col overflow-y-auto" aria-label="Drive folders inside">
      {#each folders as folder (folder.id)}
        <li class="flex h-10 min-w-0 items-center gap-2 px-2">
          <input
            type="checkbox"
            class="size-5 flex-none accent-action"
            aria-label={`Copy ${folder.name}`}
            checked={isTicked(ticked, folder)}
            onchange={() => onticked(toggle(ticked, folder))}
          />
          <button
            type="button"
            class="flex min-w-0 flex-1 items-center gap-3 rounded-control text-left text-row hover:bg-hover"
            title={`Open ${folder.name}`}
            onclick={() => load(stepIn(trail, folder))}
          >
            <Folder class="size-4 flex-none text-action" aria-hidden="true" />
            <span class="truncate">{folder.name}</span>
            <ChevronRight class="ml-auto size-4 flex-none text-ink-2" aria-hidden="true" />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>
