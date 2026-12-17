<script lang="ts">
  import AlertTriangle from '@lucide/svelte/icons/alert-triangle';
  import Info from '@lucide/svelte/icons/info';
  import KeyRound from '@lucide/svelte/icons/key-round';
  import { Button } from '$lib/ui';
  import { limitText, vault } from '$lib/vault';
  import Step from './Step.svelte';
</script>

<Step title="Keep some files to yourself" badge>
  <p>
    Files in the vault are encrypted in this browser before they are sent. The server keeps them,
    but it cannot read their content or their names. Neither can the person who runs it.
  </p>
  <ul class="flex flex-col gap-3">
    <li class="flex gap-3">
      <KeyRound class="mt-0.5 size-5 flex-none" aria-hidden="true" />
      <span>You open the vault with a passphrase that only you know.</span>
    </li>
    <li class="flex gap-3">
      <AlertTriangle class="mt-0.5 size-5 flex-none" aria-hidden="true" />
      <span
        ><strong class="font-bold">Nobody can reset it.</strong> If you lose both the passphrase and the
        recovery key, the files are gone.</span
      >
    </li>
    <li class="flex gap-3">
      <Info class="mt-0.5 size-5 flex-none" aria-hidden="true" />
      <span
        >Files in the vault have no previews, no share links and no desktop sync. One file can be up
        to {limitText(vault.fileLimit)}.</span
      >
    </li>
  </ul>
  <div><Button variant="primary" onclick={() => vault.startCreate()}>Create a vault</Button></div>
  <p class="text-small text-ink-2">
    The server still sees how many files there are, how big they are and when they change.
  </p>
</Step>
