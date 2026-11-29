<script lang="ts">
  import AppShell from '../../AppShell.svelte';

  let { withPanel = false }: { withPanel?: boolean } = $props();
</script>

<AppShell>
  <h1>Page content</h1>
  {#snippet panel()}
    {#if withPanel}<aside aria-label="Transfers">Transfers</aside>{/if}
  {/snippet}
</AppShell>
