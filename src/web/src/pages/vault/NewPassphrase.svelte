<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import { onMount } from 'svelte';
  import { Button, Field } from '$lib/ui';
  import { vault } from '$lib/vault';

  // The two passphrase fields with a suggestion. The rule itself is the vault core's: `error` is its answer.
  let {
    passphrase = $bindable(''),
    again = $bindable(''),
    label = 'Passphrase',
    error,
  }: { passphrase: string; again: string; label?: string; error?: string } = $props();

  /** Null while the vault core loads, and for good when it cannot. */
  let suggestion = $state<string | null>(null);
  let failed = $state(false);
  const differs = $derived(again !== '' && again !== passphrase);

  async function suggest() {
    suggestion = await vault.suggestPassphrase();
    failed = suggestion === null;
  }

  function use() {
    if (suggestion !== null) passphrase = again = suggestion;
  }

  onMount(() => void suggest());
</script>

<!-- It has its place from the start: coming later, it would push the form down under a click. -->
{#if !failed}
  <div class="flex flex-col gap-3 rounded-card border border-line bg-raised p-4">
    <p class="text-small font-[650] text-ink-2">Suggested for you</p>
    <p class="min-h-[3lh] font-code break-words sm:min-h-[2lh]">{suggestion}</p>
    <div class="flex flex-wrap gap-2">
      <Button size="sm" disabled={suggestion === null} onclick={use}>
        <Check class="size-4" aria-hidden="true" />Use this one
      </Button>
      <Button size="sm" variant="ghost" disabled={suggestion === null} onclick={suggest}>
        <RefreshCw class="size-4" aria-hidden="true" />Another
      </Button>
    </div>
  </div>
{/if}
<Field
  {label}
  type="password"
  autocomplete="new-password"
  helper="At least 12 characters. It is checked here and never leaves this browser."
  bind:value={passphrase}
  {error}
/>
<Field
  label="{label} again"
  type="password"
  autocomplete="new-password"
  bind:value={again}
  error={differs ? 'The two are not the same.' : undefined}
/>
