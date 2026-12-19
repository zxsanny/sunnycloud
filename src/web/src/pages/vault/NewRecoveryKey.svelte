<script lang="ts">
  import { Banner, Button, Field, Modal } from '$lib/ui';
  import { failureText, vault } from '$lib/vault';

  let { onclose }: { onclose: () => void } = $props();

  let passphrase = $state('');
  let making = $state(false);
  let elsewhere = $state(false);
  let error = $state<string | undefined>(undefined);
  const id = $props.id();

  /** On success the page shows the new key once (phase `recovery`) and this dialog is gone with the open vault. */
  async function make(event: SubmitEvent) {
    event.preventDefault();
    if (passphrase === '' || making) return;
    making = true;
    elsewhere = false;
    error = undefined;
    const end = await vault.newRecoveryKey(passphrase);
    making = false;
    if (end === 'changedElsewhere') elsewhere = true;
    else if (end !== 'changed') error = failureText(end);
  }
</script>

{#snippet footer()}
  <Button variant="ghost" disabled={making} onclick={onclose}>Cancel</Button>
  <Button
    type="submit"
    form="{id}-form"
    variant="primary"
    loading={making}
    disabled={passphrase === ''}
    disabledReason="Type your passphrase first.">Make a new key</Button
  >
{/snippet}

<Modal title="Make a new recovery key" width={560} {onclose} {footer}>
  <p class="text-small text-ink-2">
    The new key is shown once. From then on the old recovery key no longer opens the vault. Your
    passphrase and your files stay as they are.
  </p>
  <form id="{id}-form" class="flex flex-col gap-5" onsubmit={make}>
    <Field
      label="Your passphrase"
      type="password"
      autocomplete="current-password"
      bind:value={passphrase}
      {error}
    />
  </form>
  {#if elsewhere}
    <Banner variant="warning">
      <strong class="font-bold">Changed on another device.</strong> The vault was changed elsewhere while
      this window was open, so no new key was made. Try again.
    </Banner>
  {/if}
</Modal>
