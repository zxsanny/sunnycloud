<script lang="ts">
  import { onDestroy } from 'svelte';
  import { folderStore } from '$lib/files';
  import MoveDialog from './MoveDialog.svelte';
  import RenameDialog from './RenameDialog.svelte';
  import { rowDialog } from './rowDialog.svelte';
  import ShareDialog from './ShareDialog.svelte';

  const close = () => (rowDialog.current = null);

  // A dialog belongs to the folder it was opened in: opening another folder closes it, and so does the end of a share.
  $effect(() => {
    const open = rowDialog.current;
    const folder = folderStore.folder;
    const left = folder !== null && open?.node.parent_id !== folder.node_id;
    if (open && (left || folderStore.status === 'ended')) close();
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
