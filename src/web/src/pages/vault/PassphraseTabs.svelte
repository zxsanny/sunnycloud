<script lang="ts">
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import { onMount } from 'svelte';
  import { Button, CopyButton } from '$lib/ui';
  import { vault } from '$lib/vault';
  import NewPassphrase from './NewPassphrase.svelte';
  import type { PassphraseMode } from './words';

  // Two ways to a passphrase: six words that the vault core picks, or one of the person's own. The words survive a
  // step back: a new set comes only from "Another".
  let {
    mode = $bindable('words'),
    words = $bindable(''),
    passphrase = $bindable(''),
    again = $bindable(''),
    label = 'Passphrase',
    error,
  }: {
    mode: PassphraseMode;
    words: string;
    passphrase: string;
    again: string;
    label?: string;
    error?: string;
  } = $props();

  /** The vault core could not make words: only the own passphrase is offered. */
  let failed = $state(false);
  const id = $props.id();
  const TABS: [PassphraseMode, string][] = [
    ['words', 'Six random words'],
    ['own', 'My own passphrase'],
  ];

  async function suggest() {
    const made = await vault.suggestPassphrase();
    failed = made === null;
    words = made ?? '';
    if (failed) mode = 'own';
  }

  onMount(() => {
    if (words === '') void suggest();
  });
</script>

{#if !failed}
  <div
    class="flex gap-1 border-b border-line"
    role="tablist"
    aria-label="How to choose the passphrase"
  >
    {#each TABS as [key, text] (key)}
      <button
        type="button"
        role="tab"
        id="{id}-{key}"
        aria-controls="{id}-panel"
        aria-selected={mode === key}
        class="h-10 rounded-t-control px-3 text-row font-[650] {mode === key
          ? 'border-b-2 border-action text-ink'
          : 'text-ink-2 hover:bg-hover'}"
        onclick={() => (mode = key)}
      >
        {text}
      </button>
    {/each}
  </div>
{/if}
<div id="{id}-panel" role="tabpanel" aria-labelledby="{id}-{mode}" class="flex flex-col gap-5">
  {#if mode === 'words'}
    <p class="text-small text-ink-2">
      Picked at random in this browser. Six words are strong on their own: there is nothing to add.
    </p>
    <!-- Its height is kept while the vault core loads: coming later, the words would push the form down. -->
    <div class="flex flex-col gap-3 rounded-card border border-line bg-raised p-4">
      <p class="min-h-[3lh] font-code text-h3 leading-8 break-words sm:min-h-[2lh]" data-words>
        {words}
      </p>
      <div class="flex flex-wrap gap-2">
        <Button size="sm" variant="ghost" disabled={words === ''} onclick={suggest}>
          <RefreshCw class="size-4" aria-hidden="true" />Another
        </Button>
        <CopyButton text={words} label="Copy the words" />
      </div>
    </div>
    <p class="text-small text-ink-2">
      Learn them or keep them in your password manager. Next you type them once, to check.
    </p>
  {:else}
    <NewPassphrase bind:passphrase bind:again {label} {error} />
  {/if}
</div>
