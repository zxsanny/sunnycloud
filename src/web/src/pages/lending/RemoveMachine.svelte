<script lang="ts">
  import type { ApiError, Result, StorageMachine } from '$lib/api';
  import { Button, Modal } from '$lib/ui';
  import SectionError from '../account/SectionError.svelte';

  interface Props {
    machine: StorageMachine;
    remove: (id: string) => Promise<Result<unknown>>;
    onclose: () => void;
    onremoved: () => Promise<void>;
  }

  let { machine, remove, onclose, onremoved }: Props = $props();

  let removing = $state(false);
  let refusal = $state<ApiError | null>(null);

  async function confirm() {
    removing = true;
    refusal = null;
    const result = await remove(machine.id);
    removing = false;
    if (!result.ok) {
      refusal = result.error;
      return;
    }
    onclose();
    await onremoved();
  }
</script>

{#snippet footer()}
  <Button variant="ghost" disabled={removing} onclick={onclose}>Cancel</Button>
  <Button variant="danger" loading={removing} onclick={confirm}>Remove computer</Button>
{/snippet}
<Modal title="Remove {machine.name}?" closeLabel="Close confirmation" {onclose} {footer}>
  <p class="text-row">
    It gets no more files and is asked to erase its copies the next time it is on. The files on the
    server are not touched, and their second copies are made on other computers if there is room.
  </p>
  {#if refusal}
    <SectionError what="The computer was not removed." error={refusal} />
  {/if}
</Modal>
