<script lang="ts">
  import { notices } from '$lib/notices';
  import { Banner, Button, Modal } from '$lib/ui';
  import { failureText, vault } from '$lib/vault';
  import NewPassphrase from './NewPassphrase.svelte';

  let { onclose }: { onclose: () => void } = $props();

  let passphrase = $state('');
  let again = $state('');
  let saving = $state(false);
  let elsewhere = $state(false);
  let error = $state<string | undefined>(undefined);
  const id = $props.id();
  const ready = $derived(passphrase !== '' && passphrase === again);

  async function change(event: SubmitEvent) {
    event.preventDefault();
    if (!ready || saving) return;
    saving = true;
    elsewhere = false;
    error = undefined;
    const end = await vault.changePassphrase(passphrase);
    saving = false;
    if (end === 'changedElsewhere') elsewhere = true;
    else if (end !== 'changed') error = failureText(end);
    else {
      notices.show({
        key: 'vault-passphrase',
        variant: 'info',
        title: 'The passphrase was changed.',
        text: 'Use the new one the next time you open the vault.',
        dismissible: true,
      });
      onclose();
    }
  }
</script>

{#snippet footer()}
  <Button variant="ghost" disabled={saving} onclick={onclose}>Cancel</Button>
  <Button
    type="submit"
    form="{id}-form"
    variant="primary"
    loading={saving}
    disabled={!ready}
    disabledReason="Type the new passphrase twice first.">Change</Button
  >
{/snippet}

<Modal title="Change the passphrase" width={560} {onclose} {footer}>
  <p class="text-small text-ink-2">
    Your files and your recovery key stay as they are. Other devices ask for the new passphrase the
    next time.
  </p>
  <form id="{id}-form" class="flex flex-col gap-5" onsubmit={change}>
    <NewPassphrase bind:passphrase bind:again label="New passphrase" {error} />
  </form>
  {#if elsewhere}
    <Banner variant="warning">
      <strong class="font-bold">Changed on another device.</strong> The passphrase was changed elsewhere
      while this window was open. Yours was not saved. Try again if you still want to change it.
    </Banner>
  {/if}
</Modal>
