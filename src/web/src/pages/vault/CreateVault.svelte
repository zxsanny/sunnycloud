<script lang="ts">
  import { navigate } from '$lib/router';
  import { Button, Field } from '$lib/ui';
  import { limitText, vault } from '$lib/vault';
  import ConfirmWords from './ConfirmWords.svelte';
  import PassphraseTabs from './PassphraseTabs.svelte';
  import Step from './Step.svelte';
  import { sameWords, type PassphraseMode } from './words';

  let step = $state<'choose' | 'confirm'>('choose');
  let mode = $state<PassphraseMode>('words');
  let words = $state('');
  let passphrase = $state('');
  let again = $state('');
  let typed = $state('');
  let name = $state(vault.name);
  let creating = $state(false);
  const named = $derived(name.trim() !== '');
  const chosen = $derived(
    mode === 'words' ? words !== '' : passphrase !== '' && passphrase === again,
  );

  async function create(secret: string) {
    if (creating) return;
    creating = true;
    await vault.create(secret, name.trim());
    creating = false;
  }

  function next(event: SubmitEvent) {
    event.preventDefault();
    if (!chosen || !named) return;
    if (mode === 'own') {
      void create(passphrase);
      return;
    }
    typed = '';
    step = 'confirm';
  }

  function confirm(event: SubmitEvent) {
    event.preventDefault();
    if (sameWords(typed, words)) void create(words);
  }
</script>

{#if step === 'choose'}
  <Step title="Choose a passphrase">
    <p>
      You type it each time you open the vault. To share the vault you tell people its passphrase,
      so give each vault a passphrase of its own.
    </p>
    <form class="flex flex-col gap-5" onsubmit={next}>
      <PassphraseTabs
        bind:mode
        bind:words
        bind:passphrase
        bind:again
        error={vault.problem ?? undefined}
      />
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
          disabled={!chosen || !named}
          disabledReason={named ? 'Type the passphrase twice first.' : 'Give the vault a name.'}
          >{mode === 'words' ? 'Next' : 'Create the vault'}</Button
        >
        <Button variant="ghost" disabled={creating} onclick={() => navigate('/vaults')}
          >Cancel</Button
        >
      </div>
    </form>
    <p class="text-small text-ink-2">
      Files in a vault have no previews, no share links and no desktop sync. One file can be up to
      {limitText(vault.fileLimit)}. The server still sees how many files there are, how big they are
      and when they change.
    </p>
  </Step>
{:else}
  <Step title="Check the six words">
    <form class="flex flex-col gap-5" onsubmit={confirm}>
      <ConfirmWords {words} bind:typed error={vault.problem ?? undefined} />
      <div class="flex gap-2">
        <Button
          type="submit"
          variant="primary"
          loading={creating}
          disabled={!sameWords(typed, words)}
          disabledReason="Type the six words first.">Create the vault</Button
        >
        <Button variant="ghost" disabled={creating} onclick={() => (step = 'choose')}>Back</Button>
      </div>
    </form>
  </Step>
{/if}
