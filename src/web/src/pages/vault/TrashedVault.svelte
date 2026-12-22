<script lang="ts">
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import { Banner, Button } from '$lib/ui';
  import { vault } from '$lib/vault';
  import Step from './Step.svelte';

  let busy = $state(false);

  async function restore() {
    busy = true;
    await vault.restoreFromTrash();
    busy = false;
  }
</script>

<!-- The vault's folder was deleted (ADR-008): it waits in the Trash until its time runs out, then it is gone. -->
<Step title="“{vault.name}” is in the trash">
  <p class="flex gap-3">
    <Trash2 class="mt-0.5 size-5 flex-none" aria-hidden="true" />
    <span>
      The vault was deleted with everything in it. You can restore it as it was, with the same
      passphrase and recovery key, until it is removed from the Trash for good.
    </span>
  </p>
  {#if vault.problem}
    <Banner variant="danger">{vault.problem}</Banner>
  {/if}
  <div class="flex gap-3">
    <Button variant="primary" loading={busy} onclick={restore}>Restore vault</Button>
    <a class="self-center text-link underline" href="/trash">Open the Trash</a>
  </div>
</Step>
