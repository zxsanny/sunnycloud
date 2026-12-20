<script lang="ts">
  import type { GoogleDriveImportStart } from '$lib/api';
  import { Button, Field } from '$lib/ui';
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

  // The whole Drive for now: how a person picks folders waits on the owner's decision (decisions.md D17).
  let includeShared = $state(false);
  let target = $state('Google Drive');

  const targetError = $derived(target.trim() === '' ? 'Name a folder to copy into.' : undefined);

  function start(event: SubmitEvent) {
    event.preventDefault();
    if (targetError !== undefined) return;
    onstart({ target: target.trim(), include_shared: includeShared, keep_in_sync: true });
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
        Your whole Drive is copied. Google Docs, Sheets and Slides arrive as Word, Excel and
        PowerPoint files. Before anything is copied, the server checks that it fits in your free
        space.
      </p>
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
          disabled={targetError !== undefined}
          disabledReason="Name a folder to copy into."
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
