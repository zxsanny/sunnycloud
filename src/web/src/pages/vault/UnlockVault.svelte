<script lang="ts">
  import { Banner, Button, Field } from '$lib/ui';
  import { vault } from '$lib/vault';
  import Step from './Step.svelte';

  let by = $state<'passphrase' | 'recovery'>('passphrase');
  let secret = $state('');
  let opening = $state(false);

  async function open(event: SubmitEvent) {
    event.preventDefault();
    if (secret === '' || opening) return;
    opening = true;
    await vault.unlock(secret, by);
    opening = false;
  }

  function change() {
    by = by === 'passphrase' ? 'recovery' : 'passphrase';
    secret = '';
    vault.problem = null;
  }
</script>

<Step title="“{vault.name}” is locked" badge>
  {#if vault.sharedBy}
    <p class="text-small text-ink-2">
      {vault.sharedBy.owner} shares this vault with you. It opens with their passphrase or recovery key.
    </p>
  {/if}
  {#if vault.cutOff > 0}
    <Banner variant="warning">
      {vault.cutOff === 1 ? '1 file was' : `${vault.cutOff} files were`} not added, because the vault
      was locked before {vault.cutOff === 1 ? 'it was' : 'they were'} encrypted.
    </Banner>
  {/if}
  {#if vault.zipCutOff}
    <Banner variant="warning">
      The download of the whole vault was not finished, because the vault was locked. Nothing was
      saved.
    </Banner>
  {/if}
  <form class="flex flex-col gap-5" onsubmit={open}>
    {#if by === 'passphrase'}
      <Field
        label="Passphrase"
        type="password"
        autocomplete="current-password"
        bind:value={secret}
        error={vault.problem ?? undefined}
      />
    {:else}
      <Field
        label="Recovery key"
        mono
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
        bind:value={secret}
        error={vault.problem ?? undefined}
      />
    {/if}
    <div class="flex flex-wrap items-center gap-3">
      <Button
        type="submit"
        variant="primary"
        loading={opening}
        disabled={secret === ''}
        disabledReason="Type it first.">Open</Button
      >
      <Button variant="ghost" disabled={opening} onclick={change}
        >{by === 'passphrase' ? 'Use the recovery key' : 'Use the passphrase'}</Button
      >
    </div>
  </form>
  <p class="text-small text-ink-2">
    Opening takes a second or two. That is on purpose: it slows down anyone who tries to guess.
  </p>
</Step>
