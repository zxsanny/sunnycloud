<script lang="ts">
  import { Button, Field } from '$lib/ui';
  import { vault } from '$lib/vault';
  import NewPassphrase from './NewPassphrase.svelte';
  import Step from './Step.svelte';

  let passphrase = $state('');
  let again = $state('');
  let name = $state('Vault');
  let creating = $state(false);
  const ready = $derived(passphrase !== '' && passphrase === again && name.trim() !== '');

  async function create(event: SubmitEvent) {
    event.preventDefault();
    if (!ready || creating) return;
    creating = true;
    await vault.create(passphrase, name.trim());
    creating = false;
  }
</script>

<Step title="Choose a passphrase">
  <p>You type it each time you open the vault. The easiest strong one is six random words.</p>
  <form class="flex flex-col gap-5" onsubmit={create}>
    <NewPassphrase bind:passphrase bind:again error={vault.problem ?? undefined} />
    <Field
      label="Name of the vault"
      bind:value={name}
      autocomplete="off"
      helper="The server can read this name, unlike the names inside the vault."
    />
    <div class="flex gap-2">
      <Button
        type="submit"
        variant="primary"
        loading={creating}
        disabled={!ready}
        disabledReason="Type the passphrase twice first.">Create the vault</Button
      >
      <Button variant="ghost" disabled={creating} onclick={() => vault.cancelCreate()}
        >Cancel</Button
      >
    </div>
  </form>
</Step>
