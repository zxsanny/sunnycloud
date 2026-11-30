<script lang="ts">
  import { onDestroy } from 'svelte';
  import { folderStore } from '$lib/files';
  import MoveDialog from './MoveDialog.svelte';
  import RenameDialog from './RenameDialog.svelte';
  import { rowDialog } from './rowDialog.svelte';
  import ShareDialog from './ShareDialog.svelte';

  const close = () => (rowDialog.current = null);

  // A dialog belongs to the folder it was opened in: opening another folder closes it.
  $effect(() => {
    const open = rowDialog.current;
    const folder = folderStore.folder;
    if (open && folder && open.node.parent_id !== folder.node_id) close();
  });
  onDestroy(close);
</script>

{#if rowDialog.current?.kind === 'share'}
  <ShareDialog node={rowDialog.current.node} onclose={close} />
{:else if rowDialog.current?.kind === 'rename'}
  <RenameDialog node={rowDialog.current.node} onclose={close} />
{:else if rowDialog.current?.kind === 'move'}
  <MoveDialog nodes={[rowDialog.current.node]} onclose={close} />
{/if}
