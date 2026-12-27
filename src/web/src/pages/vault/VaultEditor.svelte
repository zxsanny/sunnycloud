<script lang="ts">
  import { onMount } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { editorOf } from '$lib/files';
  import type { Room } from '$lib/live/room';
  import { browserDownloadEnv, savedName } from '$lib/transfer';
  import { Button, Modal } from '$lib/ui';
  import { failureText, vault } from '$lib/vault';
  import SheetEditor from '../files/SheetEditor.svelte';
  import WordEditor from '../files/WordEditor.svelte';
  import type { SealedFile } from '../files/sealedFile';
  import { storeVersion } from './storeVersion';

  /**
   * A workbook or a Word document of the vault in the editor of the Files page. The file is decrypted and edited on this
   * page alone; what is stored is encrypted here first.
   */
  let { node, editable, onclose }: { node: NodeView; editable: boolean; onclose: () => void } =
    $props();

  // The list behind the editor brings a new row after every save; the open file stays the same.
  // svelte-ignore state_referenced_locally
  const file = node;
  const label = vault.labelOf(file) ?? '';
  const kind = editorOf({ name: label, media_type: null }) === 'word' ? 'word' : 'sheet';

  let refused = $state<string | null>(null);
  let sealed = $state.raw<SealedFile | null>(null);
  let unsaved = $state(false);
  let room: Room | null = null;
  let closed = false;

  async function open() {
    refused = null;
    const { MOST_OFFICE_BYTES, openRoom } = await import('$lib/live/room');
    const TOO_LARGE = 'This file is too large to be edited here. Download it to open it.';
    // What encryption adds is far below this margin.
    if ((file.size ?? 0) > MOST_OFFICE_BYTES * 1.1) return void (refused = TOO_LARGE);
    const openFile = vault.openFile(file);
    const read = await openFile.read();
    if (closed) return;
    if (!read.ok) return void (refused = failureText(read.failure));
    const original = new Uint8Array(await read.value.content.arrayBuffer());
    if (closed) return;
    if (original.length > MOST_OFFICE_BYTES) return void (refused = TOO_LARGE);
    const opened = openRoom({
      kind,
      original,
      revisionId: read.value.revisionId,
      mayEdit: editable,
      store: (content, base, signal) => storeVersion(openFile, content, base, signal),
      onunsaved: (now) => (unsaved = now),
    });
    room = opened;
    sealed = {
      label,
      socket: opened.enter,
      save: opened.save,
      get unsaved() {
        return unsaved;
      },
      download: async () => {
        const name = savedName(label, 'file');
        const { content, current } = await opened.file();
        const now = new File([content as Uint8Array<ArrayBuffer>], name);
        browserDownloadEnv().saveFile(now, name);
        return current;
      },
    };
  }

  function start() {
    open().catch((cause: unknown) => {
      console.error('The editor was not loaded.', cause);
      refused = 'The file could not be opened.';
    });
  }

  onMount(() => {
    start();
    return () => {
      closed = true;
      room?.end();
    };
  });
</script>

{#if sealed && kind === 'word'}
  <WordEditor node={file} {sealed} {onclose} />
{:else if sealed}
  <SheetEditor node={file} {sealed} {onclose} />
{:else}
  <Modal title={label} {onclose}>
    {#if refused === null}
      <p role="status">Opening the file.</p>
    {:else}
      <p role="alert">{refused}</p>
    {/if}
    {#snippet footer()}
      <Button variant="ghost" onclick={onclose}>Close</Button>
      {#if refused !== null}
        <Button onclick={start}>Try again</Button>
        <Button
          variant="primary"
          onclick={() => {
            void vault.download(file);
            onclose();
          }}>Download</Button
        >
      {/if}
    {/snippet}
  </Modal>
{/if}
