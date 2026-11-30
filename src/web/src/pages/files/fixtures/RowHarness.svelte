<script lang="ts">
  import type { NodeView } from '$lib/api';
  import RowActions from '../RowActions.svelte';
  import RowDialogs from '../RowDialogs.svelte';

  // One row's menu with the page-level dialogs it opens, as FilesPage composes them; `row` false is the row
  // scrolled out of the rendered window.
  let { node, row = true }: { node: NodeView; row?: boolean } = $props();
</script>

{#if row}
  <RowActions {node} />
{/if}
<RowDialogs />
