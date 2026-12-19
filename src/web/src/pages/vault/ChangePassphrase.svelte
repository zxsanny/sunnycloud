<script lang="ts">
  import { notices } from '$lib/notices';
  import { Banner, Button, Modal } from '$lib/ui';
  import { failureText, vault } from '$lib/vault';
  import ConfirmWords from './ConfirmWords.svelte';
  import PassphraseTabs from './PassphraseTabs.svelte';
  import { sameWords, type PassphraseMode } from './words';

  let { onclose }: { onclose: () => void } = $props();

  let step = $state<'choose' | 'confirm'>('choose');
  let mode = $state<PassphraseMode>('words');
  let words = $state('');
  let passphrase = $state('');
  let again = $state('');
  let typed = $state('');
  let saving = $state(false);
  let elsewhere = $state(false);
  let error = $state<string | undefined>(undefined);
  const id = $props.id();
  const chosen = $derived(
    mode === 'words' ? words !== '' : passphrase !== '' && passphrase === again,
  );
  const ready = $derived(step === 'choose' ? chosen : sameWords(typed, words));

  async function change(secret: string) {
    saving = true;
    elsewhere = false;
    error = undefined;
    const end = await vault.changePassphrase(secret);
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

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!ready || saving) return;
    if (step === 'confirm') void change(words);
    else if (mode === 'own') void change(passphrase);
    else {
      typed = '';
      step = 'confirm';
    }
  }
</script>

{#snippet footer()}
  {#if step === 'confirm'}
    <Button variant="ghost" disabled={saving} onclick={() => (step = 'choose')}>Back</Button>
  {:else}
    <Button variant="ghost" disabled={saving} onclick={onclose}>Cancel</Button>
  {/if}
  <Button
    type="submit"
    form="{id}-form"
    variant="primary"
    loading={saving}
    disabled={!ready}
    disabledReason={step === 'confirm'
      ? 'Type the six words first.'
      : 'Type the new passphrase twice first.'}
    >{step === 'choose' && mode === 'words' ? 'Next' : 'Change'}</Button
  >
{/snippet}

<Modal title="Change the passphrase" width={560} {onclose} {footer}>
  <p class="text-small text-ink-2">
    Your files and your recovery key stay as they are. Other devices ask for the new passphrase the
    next time.
  </p>
  <form id="{id}-form" class="flex flex-col gap-5" onsubmit={submit}>
    {#if step === 'choose'}
      <PassphraseTabs
        bind:mode
        bind:words
        bind:passphrase
        bind:again
        label="New passphrase"
        {error}
      />
    {:else}
      <ConfirmWords {words} bind:typed {error} />
    {/if}
  </form>
  {#if elsewhere}
    <Banner variant="warning">
      <strong class="font-bold">Changed on another device.</strong> The passphrase was changed elsewhere
      while this window was open. Yours was not saved. Try again if you still want to change it.
    </Banner>
  {/if}
</Modal>
