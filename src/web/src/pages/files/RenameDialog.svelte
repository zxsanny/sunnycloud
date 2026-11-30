<script lang="ts">
  import type { NodeView } from '$lib/api';
  import { folderStore } from '$lib/files';
  import { Button, Field, Modal } from '$lib/ui';
  import { refusalText } from './refusals.svelte';

  let { node, onclose }: { node: NodeView; onclose: () => void } = $props();

  // svelte-ignore state_referenced_locally
  let name = $state(node.name);
  let error = $state<string | undefined>(undefined);
  let saving = $state(false);
  const id = $props.id();
  const unchanged = $derived(name.trim() === '' || name.trim() === node.name);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (unchanged || saving) return;
    saving = true;
    error = undefined;
    const result = await folderStore.renameNode(node, name.trim());
    saving = false;
    // The refusal stays under the field and the listing keeps the old name.
    if (result.ok) onclose();
    else error = refusalText('rename', result.error);
  }
</script>

{#snippet footer()}
  <Button variant="ghost" disabled={saving} onclick={onclose}>Cancel</Button>
  <Button
    type="submit"
    form="{id}-form"
    variant="primary"
    loading={saving}
    disabled={unchanged}
    disabledReason="Type a new name first."
  >
    Rename
  </Button>
{/snippet}

<Modal title="Rename {node.name}" closeLabel="Close rename dialog" {onclose} {footer}>
  <form id="{id}-form" onsubmit={save}>
    <Field label="New name" bind:value={name} {error} autocomplete="off" spellcheck="false" />
  </form>
</Modal>
