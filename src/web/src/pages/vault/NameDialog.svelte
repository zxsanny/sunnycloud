<script lang="ts">
  import { Banner, Button, Field, Modal } from '$lib/ui';

  // A name for a new folder, or a new name for an entry. The server cannot see that a name is taken, so the page asks.
  let {
    title,
    action,
    start = '',
    taken,
    save,
    onclose,
  }: {
    title: string;
    action: string;
    start?: string;
    taken: (name: string) => boolean;
    /** Resolves to the reason when it did not work. */
    save: (name: string) => Promise<string | null>;
    onclose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let name = $state(start);
  let error = $state<string | undefined>(undefined);
  let saving = $state(false);
  /** The name the person was warned about: the same one a second time is meant. */
  let warned = $state<string | null>(null);
  const id = $props.id();
  const wanted = $derived(name.trim());
  const unchanged = $derived(wanted === '' || wanted === start);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (unchanged || saving) return;
    error = undefined;
    if (taken(wanted) && warned !== wanted) {
      warned = wanted;
      return;
    }
    saving = true;
    const problem = await save(wanted);
    saving = false;
    if (problem === null) onclose();
    else error = problem;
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
    disabledReason="Type a name first.">{warned === wanted ? 'Use it anyway' : action}</Button
  >
{/snippet}

<Modal {title} width={560} {onclose} {footer}>
  <form id="{id}-form" onsubmit={submit}>
    <Field label="Name" bind:value={name} {error} autocomplete="off" spellcheck="false" />
  </form>
  {#if warned !== null && warned === wanted}
    <Banner variant="warning">This folder already has an item with this name.</Banner>
  {/if}
</Modal>
