<script lang="ts">
  import Modal from '../Modal.svelte';

  let open = $state(false);
</script>

<button type="button" onclick={() => (open = true)}>Rename…</button>
{#if open}
  <Modal title="Rename photo.jpg" width={560} onclose={() => (open = false)}>
    <label>Name <input value="photo.jpg" /></label>
    {#snippet footer()}
      <button type="button" disabled>Keep</button>
      <button type="button">Save</button>
    {/snippet}
  </Modal>
{/if}
