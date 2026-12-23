<script lang="ts">
  import type { GoogleDriveFolder, GoogleDriveImportStart } from '$lib/api';
  import { Button, Field } from '$lib/ui';
  import FolderPicker from './FolderPicker.svelte';
  import { startBlocked, startBody, toggle, type CopyMode } from './picker';
  import type { Action } from './view';

  interface Props {
    actions: Action[];
    busy: Action | null;
    /** What the last run left, shown above the button that starts a new one. */
    outcome: string | null;
    onchoose: () => void;
    onback: () => void;
    onstart: (choices: GoogleDriveImportStart) => void;
  }

  let { actions, busy, outcome, onchoose, onback, onstart }: Props = $props();

  let mode = $state<CopyMode>('whole');
  let ticked = $state<GoogleDriveFolder[]>([]);
  let includeShared = $state(false);
  let target = $state('Google Drive');

  const targetError = $derived(target.trim() === '' ? 'Name a folder to copy into.' : undefined);
  const blocked = $derived(startBlocked({ mode, ticked, includeShared, target }));

  function start(event: SubmitEvent) {
    event.preventDefault();
    if (blocked !== undefined) return;
    onstart(startBody({ mode, ticked, includeShared, target }));
  }
</script>

<section
  class="flex flex-col gap-3 rounded-card border border-line bg-raised p-5"
  aria-labelledby="drive-choose-h"
>
  <h2 id="drive-choose-h" class="text-h3">Copy your Drive</h2>
  {#if actions.includes('start')}
    <form class="flex flex-col gap-4" onsubmit={start} aria-label="Choose what to copy">
      <p class="text-small text-ink-2">
        Google Docs, Sheets and Slides arrive as Word, Excel and PowerPoint files. Before anything
        is copied, the server checks that it fits in your free space.
      </p>
      <fieldset class="flex flex-col gap-2">
        <legend class="mb-1 text-small font-[650]">What to copy</legend>
        <label class="flex items-center gap-2 text-small">
          <input type="radio" class="accent-action" value="whole" bind:group={mode} />
          Whole Drive
        </label>
        <label class="flex items-center gap-2 text-small">
          <input type="radio" class="accent-action" value="chosen" bind:group={mode} />
          Chosen folders
        </label>
      </fieldset>
      {#if mode === 'chosen'}
        <FolderPicker {ticked} onticked={(next) => (ticked = next)} />
        <p class="text-small text-ink-2">
          Folders others shared with you are not in My Drive: the switch below copies them all.
        </p>
        {#if ticked.length > 0}
          <ul class="flex flex-col gap-1" aria-label="Chosen folders">
            {#each ticked as folder (folder.id)}
              <li class="flex items-center justify-between gap-2 text-small">
                <span class="truncate">{folder.name}</span>
                <Button size="sm" variant="ghost" onclick={() => (ticked = toggle(ticked, folder))}>
                  Remove
                </Button>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
      <div class="flex items-center justify-between gap-4">
        <label class="text-small font-[650]" for="drive-shared">Include files shared with me</label>
        <input
          id="drive-shared"
          type="checkbox"
          role="switch"
          class="size-5 accent-action"
          bind:checked={includeShared}
        />
      </div>
      <Field
        label="Copy into"
        bind:value={target}
        error={targetError}
        helper="A folder of your files, such as Google Drive or Imports/Drive. Missing folders are created."
      />
      <div class="flex flex-wrap gap-2">
        <Button
          onclick={onback}
          disabled={busy === 'start'}
          disabledReason="The import is starting."
        >
          Back
        </Button>
        <Button
          type="submit"
          variant="primary"
          loading={busy === 'start'}
          disabled={blocked !== undefined}
          disabledReason={blocked}
        >
          Start import
        </Button>
      </div>
    </form>
  {:else}
    {#if outcome}
      <p class="text-small text-ink-2" data-testid="drive-outcome">{outcome}</p>
    {:else}
      <p class="text-small text-ink-2">
        The copy runs on the server: you can close this page, and it goes on.
      </p>
    {/if}
    {#if actions.includes('choose')}
      <Button class="self-start" variant="primary" onclick={onchoose}>Choose what to copy</Button>
    {/if}
  {/if}
</section>
