<script lang="ts">
  import type { NodeView } from '$lib/api';
  import MoveDialog from '../files/MoveDialog.svelte';
  import { vault } from '$lib/vault';

  // The files page's move dialog, kept inside the vault and with the names opened.
  let { node, trail, onclose }: { node: NodeView; trail: NodeView[]; onclose: () => void } =
    $props();
</script>

<MoveDialog
  nodes={[node]}
  {onclose}
  start={trail}
  nameOf={(item) =>
    item.node_id === vault.rootId
      ? item.name
      : (vault.labelOf(item) ?? 'A name that cannot be read')}
  prepare={(items) => vault.openNames(items)}
/>
