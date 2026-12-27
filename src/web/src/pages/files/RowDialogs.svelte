<script lang="ts">
  import { onDestroy } from 'svelte';
  import { folderStore } from '$lib/files';
  import MoveDialog from './MoveDialog.svelte';
  import RenameDialog from './RenameDialog.svelte';
  import { rowDialog } from './rowDialog.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import PackDialog from './zip/PackDialog.svelte';
  import VersionsDialog from './VersionsDialog.svelte';

  const close = () => (rowDialog.current = null);

  // A dialog belongs to the folder it was opened in: opening another folder closes it, and so does the end of a share.
  $effect(() => {
    const open = rowDialog.current;
    const folder = folderStore.folder;
    const left =
      folder !== null && open?.nodes.some((node) => node.parent_id !== folder.node_id) === true;
    if (open && (left || folderStore.status === 'ended')) close();
  });
  onDestroy(close);
</script>

{#if rowDialog.current}
  {@const { kind, nodes, start } = rowDialog.current}
  {#if kind === 'share'}
    <ShareDialog {nodes} onclose={close} />
  {:else if kind === 'move'}
    <MoveDialog {nodes} {start} from={folderStore.trail} onclose={close} />
  {:else if kind === 'pack' || kind === 'addToZip'}
    <PackDialog {nodes} adding={kind === 'addToZip'} onclose={close} />
  {:else if kind === 'versions' && nodes[0]}
    <VersionsDialog node={nodes[0]} shareId={folderStore.shareId} onclose={close} />
  {:else if nodes[0]}
    <RenameDialog node={nodes[0]} onclose={close} />
  {/if}
{/if}
