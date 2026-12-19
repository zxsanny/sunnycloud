<script lang="ts">
  import { Field } from '$lib/ui';

  // The two fields of an own passphrase. The rule itself is the vault core's: `error` is its answer.
  let {
    passphrase = $bindable(''),
    again = $bindable(''),
    label = 'Passphrase',
    error,
  }: { passphrase: string; again: string; label?: string; error?: string } = $props();

  const differs = $derived(again !== '' && again !== passphrase);
</script>

<Field
  {label}
  type="password"
  autocomplete="new-password"
  helper="At least 12 characters and hard to guess. It is checked here and never leaves this browser."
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
