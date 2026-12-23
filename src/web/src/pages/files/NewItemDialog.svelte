<script lang="ts">
  import { onMount } from 'svelte';
  import { api, treeOf, type NodeView } from '$lib/api';
  import { folderStore } from '$lib/files';
  import { nameKey } from '$lib/files/names';
  import { transfer } from '$lib/transfer';
  import { Button, Field, Modal } from '$lib/ui';
  import { NEW_FILES, fileName, startName, type NewKind } from './newItem';
  import { refusalText } from './refusals.svelte';

  /** Asks for the name of a new folder or a new blank document and makes it in the open folder. */
  let {
    kind,
    oncreated,
    onclose,
  }: { kind: NewKind; oncreated: (node: NodeView) => void; onclose: () => void } = $props();

  // svelte-ignore state_referenced_locally
  const file = kind === 'folder' ? null : NEW_FILES[kind];

  let name = $state(file ? startName(file, folderStore.items) : '');
  let error = $state<string | undefined>(undefined);
  let creating = $state(false);
  let form: HTMLFormElement | undefined = $state();
  const id = $props.id();

  // After the dialog has put the focus on its close button. The ending stays when the person types over the name.
  onMount(() => {
    const field = form?.querySelector('input');
    field?.focus();
    if (file) field?.setSelectionRange(0, name.length - file.extension.length);
  });

  async function makeFolder(wanted: string) {
    const made = await folderStore.createFolder(wanted);
    if (made.ok) done(made.value);
    else error = refusalText('create', made.error);
  }

  async function makeFile({ extension, blank }: NonNullable<typeof file>, typed: string) {
    const { folder, shareId } = folderStore;
    if (folder === null) return;
    const wanted = fileName(typed, extension);
    // The server would keep both and give the new one a longer name.
    if (folderStore.items.some((item) => nameKey(item.name) === nameKey(wanted))) {
      error = 'A file or folder with this name already exists here.';
      return;
    }
    const target = { shareId, parentId: folder.node_id, name: wanted };
    const saved = await transfer.saveFile(await blank(), target);
    if (!saved.ok) {
      error = saved.error.text;
      return;
    }
    const made = await treeOf(api, shareId).getNode(saved.value.nodeId);
    // Without the answer the file still comes into the listing by itself, as an upload does.
    if (made.ok) done(made.value);
    else onclose();
  }

  function done(node: NodeView) {
    folderStore.upsert(node);
    onclose();
    oncreated(node);
  }

  async function create(event: SubmitEvent) {
    event.preventDefault();
    const typed = name.trim();
    if (typed === '' || creating) return;
    creating = true;
    error = undefined;
    await (file ? makeFile(file, typed) : makeFolder(typed));
    creating = false;
  }
</script>

{#snippet footer()}
  <Button variant="ghost" disabled={creating} onclick={onclose}>Cancel</Button>
  <Button
    type="submit"
    form="{id}-form"
    variant="primary"
    loading={creating}
    disabled={name.trim() === ''}
    disabledReason="Type a name first."
  >
    Create
  </Button>
{/snippet}

<Modal title={file?.title ?? 'New folder'} width={560} {onclose} {footer}>
  <form id="{id}-form" bind:this={form} onsubmit={create}>
    <Field
      label={file ? 'File name' : 'Folder name'}
      bind:value={name}
      {error}
      autocomplete="off"
      spellcheck="false"
    />
  </form>
</Modal>
