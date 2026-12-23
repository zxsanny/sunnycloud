<script lang="ts">
  import type { NodeView } from '$lib/api';
  import MoveDialog from '../files/MoveDialog.svelte';
  import { vault } from '$lib/vault';

  // The files page's move dialog, kept inside the vault and with the names opened.
  let {
    nodes,
    trail,
    onclose,
    onmoved,
  }: {
    nodes: NodeView[];
    trail: NodeView[];
    onclose: () => void;
    onmoved?: (moved: NodeView[]) => void;
  } = $props();
</script>

<MoveDialog
  {nodes}
  {onclose}
  {onmoved}
  start={trail}
  nameOf={(item) =>
    item.node_id === vault.rootId
      ? item.name
      : (vault.labelOf(item) ?? 'A name that cannot be read')}
  prepare={(items) => vault.openNames(items)}
/>
