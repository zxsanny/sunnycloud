<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import { browserDownloadEnv } from '$lib/transfer';
  import { Button, CopyButton } from '$lib/ui';
  import { vault } from '$lib/vault';
  import Step from './Step.svelte';

  let saved = $state(false);
  const key = $derived(vault.recoveryKey ?? '');

  function save() {
    const text = `sunnycloud vault recovery key\n\n${key}\n\nAnyone who has this key can open the vault. Keep it away from your computer.\n`;
    const name = 'vault-recovery-key.txt';
    browserDownloadEnv().saveFile(new File([text], name, { type: 'text/plain' }), name);
  }
</script>

<Step title="Save your recovery key">
  <p>
    It opens the vault if you forget the passphrase. It is shown only now, and nobody can show it
    again.
  </p>
  {#if vault.recoveryReplaced}
    <p data-recovery-replaced>
      Your old recovery key no longer opens the vault. Destroy it, and keep only this one.
    </p>
  {/if}
  <div class="flex flex-col gap-4 rounded-card border border-line bg-raised p-5">
    <p class="font-code text-h3 leading-8 break-words" data-recovery-key>{key}</p>
    <div class="flex flex-wrap gap-2">
      <Button size="sm" onclick={save}>
        <Download class="size-4" aria-hidden="true" />Save as a text file
      </Button>
      <CopyButton text={key} label="Copy the recovery key" />
    </div>
  </div>
  <p>
    Print it or write it down, and keep it away from this computer. Anyone who has it can open the
    vault.
  </p>
  <label class="flex items-start gap-2.5">
    <input type="checkbox" class="mt-1 size-4 accent-action" bind:checked={saved} />
    <span>I have saved the recovery key</span>
  </label>
  <div>
    <Button
      variant="primary"
      disabled={!saved}
      disabledReason="Save the recovery key first."
      onclick={() => vault.recoveryKeySaved()}>Open the vault</Button
    >
  </div>
</Step>
