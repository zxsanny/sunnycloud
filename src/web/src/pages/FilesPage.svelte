<script lang="ts">
  import FolderPlus from '@lucide/svelte/icons/folder-plus';
  import FolderUp from '@lucide/svelte/icons/folder-up';
  import LayoutGrid from '@lucide/svelte/icons/layout-grid';
  import List from '@lucide/svelte/icons/list';
  import Upload from '@lucide/svelte/icons/upload';
  import { onMount, untrack } from 'svelte';
  import {
    folderHref,
    folderStore,
    opensInEditor,
    vaultFolderHref,
    viewPreference,
  } from '$lib/files';
  import { notices } from '$lib/notices';
  import { navigate, route } from '$lib/router';
  import { session } from '$lib/session';
  import { ACCESS_TEXT, receivedShares } from '$lib/shares';
  import {
    MAX_SELECTION_FILES,
    tooManyFilesText,
    transfer,
    type UploadSelection,
  } from '$lib/transfer';
  import { realtime } from '../app/realtime';
  import { Banner, Button, EmptyState } from '$lib/ui';
  import AppShell from './AppShell.svelte';
  import Breadcrumb from './files/Breadcrumb.svelte';
  import type { MenuPlace } from './files/browse';
  import ContextMenu from './files/ContextMenu.svelte';
  import FileGrid from './files/FileGrid.svelte';
  import FileList from './files/FileList.svelte';
  import Lightbox from './files/Lightbox.svelte';
  import NewItems from './files/NewItems.svelte';
  import type { NewKind } from './files/newItem';
  import { canEdit } from './files/access.svelte';
  import { rowRefusals } from './files/refusals.svelte';
  import RowDialogs from './files/RowDialogs.svelte';
  import SelectionBar from './files/SelectionBar.svelte';
  import { Selection } from './files/selection.svelte';
  import SkeletonRow from './files/SkeletonRow.svelte';
  import FileEditor from './files/FileEditor.svelte';
  import ToolbarButton from './files/ToolbarButton.svelte';
  import TransfersPanel from './files/TransfersPanel.svelte';
  import { droppedOf, readDropped, type DropRead, type Dropped } from './files/upload/dropTree';
  import type { NodeView } from '$lib/api';

  const folderId = $derived(route.params.id ?? null);
  /** Set on the page of a folder that somebody shared with the person. */
  const shareId = $derived(route.params.share ?? null);
  const share = $derived(receivedShares.find(shareId));
  const editable = $derived(canEdit(shareId));

  /** What the dialog is making. */
  let creating = $state<NewKind | null>(null);
  let opened = $state<NodeView | null>(null);
  // Not cleared when the folder changes (the Back button): the editor may hold text that is not saved yet.
  let editing = $state<{ node: NodeView; shareId: string | null } | null>(null);
  let uploadError = $state<string | null>(null);
  let dragging = $state(false);
  const selection = new Selection();
  const grid = $derived(viewPreference.mode === 'grid');
  /** The rows on the page: the grid has every folder of the open folder, the list only the loaded pages. */
  const shown = $derived(grid ? folderStore.gridItems : folderStore.items);
  $effect(() => {
    if (grid && folderStore.foldersMissing) untrack(() => void folderStore.loadFolders());
  });
  /** Where the menu of the selection is open; it is for the selected rows that are still in the folder. */
  let menu = $state<MenuPlace | null>(null);
  const menuNodes = $derived(menu === null ? [] : selection.pick(shown));
  /** Where the menu of the empty space is open. */
  let blankMenu = $state<MenuPlace | null>(null);
  /** The server has another page of this folder and the last request for it did not fail. */
  const more = $derived(folderStore.next !== null && !folderStore.moreFailed);
  let picker: HTMLInputElement | undefined = $state();
  let folderPicker: HTMLInputElement | undefined = $state();
  /**
   * Each pick gets a fresh input: the transfer service reads the picked `FileList` lazily while it uploads, and
   * clearing an input's value would empty that very list.
   */
  let pickKey = $state(0);
  /** Set when the picker opens for a stopped upload (one id) or for all of them (null id), not for new files. */
  let resuming: { id: string | null } | null = null;
  const stopped = $derived(transfer.jobs.filter((job) => job.state === 'stopped'));

  // Opening by folder id: every visit reads the folder again (no client-side path cache).
  $effect(() => {
    creating = null;
    blankMenu = null;
    opened = null;
    menu = null;
    const id = folderId;
    const from = shareId;
    untrack(() => {
      selection.reset();
      rowRefusals.clear();
      void folderStore.open(id, from);
      realtime.follow(from === null || id === null ? null : { shareId: from, folderId: id });
    });
  });
  // Whose folder it is and what the person may do there; asked again when the server refused a change.
  $effect(() => {
    void folderStore.refusedChanges;
    if (shareId !== null) untrack(() => void receivedShares.load());
  });
  // Nothing of a share that ended stays open over the page that says so.
  $effect(() => {
    if (folderStore.status === 'ended') opened = null;
  });

  onMount(() => {
    viewPreference.init();
    // The resume records belong to the signed-in account, so they are listed once the account is known.
    void session.load().then(() => transfer.loadStopped());
    realtime.start();
    return () => realtime.stop();
  });
  // A page opened while the server was away gets its account when the live connection stands, as it gets its folder.
  $effect(() => {
    if (realtime.state !== 'live') return;
    void untrack(() => session.recover()).then((read) =>
      read ? transfer.loadStopped() : undefined,
    );
  });

  const editsHere = (node: NodeView) => opensInEditor(node) && editable;
  /** The files the viewer steps through: the loaded ones in listing order, but not those that open in the editor. */
  const viewable = $derived(
    folderStore.items.filter((node) => node.kind === 'file' && !editsHere(node)),
  );

  /** A double click, Enter or a tap: a folder is entered, a text file edited, any other file shown (AZ-4701). */
  function open(node: NodeView) {
    // The vault's folder holds encrypted names: it opens on the vault page.
    if (node.vault) navigate(vaultFolderHref(node.node_id, folderStore.shareId));
    else if (node.kind === 'folder') navigate(folderHref(node.node_id, folderStore.shareId));
    else if (editsHere(node)) editing = { node, shareId: folderStore.shareId };
    else opened = node;
  }

  /** The viewer moved to another file: it is the selected one when the viewer closes. */
  function show(node: NodeView) {
    opened = node;
    selection.only(node.node_id, true);
  }

  /** Where an upload goes: the folder that is open at this moment; null while it is loading. */
  const openFolder = () =>
    folderStore.folder && { parentId: folderStore.folder.node_id, shareId: folderStore.shareId };

  async function upload(
    selection: UploadSelection,
    emptyFolders: string[] = [],
    target = openFolder(),
  ) {
    if (selection.length === 0 && emptyFolders.length === 0) return;
    if (!target) {
      uploadError = 'The folder is still loading. Choose the files again in a moment.';
      return;
    }
    uploadError = null;
    const result = await transfer.enqueueUpload(
      selection,
      target.parentId,
      emptyFolders,
      target.shareId,
    );
    if (!result.ok) uploadError = result.error.text;
  }

  /** A right click beside the entries (theirs is handled by then): what can be made here (AZ-4762). */
  function onblank(event: MouseEvent) {
    const onControl =
      event.target instanceof Element &&
      event.target.closest('a, button, input, [role="menu"]') !== null;
    if (event.defaultPrevented || onControl) return;
    if (!editable || folderStore.status !== 'ready') return;
    event.preventDefault();
    selection.clear();
    blankMenu = { x: event.clientX, y: event.clientY };
  }

  function openPicker(resume: { id: string | null } | null = null) {
    resuming = resume;
    picker?.click();
  }

  function picked(event: Event & { currentTarget: HTMLInputElement }) {
    const files = event.currentTarget.files ?? [];
    pickKey += 1;
    const target = resuming;
    resuming = null;
    // The list goes to the service as it is: it takes the files one by one as the in-flight cap allows.
    if (target === null) void upload(files);
    else resumeStopped([...files], target.id);
  }

  /** A folder pick uploads the folder's files (with their paths) under the open folder; empty folders are not sent. */
  function pickedFolder(event: Event & { currentTarget: HTMLInputElement }) {
    const files = event.currentTarget.files ?? [];
    pickKey += 1;
    void upload(files);
  }

  /** A file picked on a row goes to that upload; files picked with the banner go only to the uploads they belong to. */
  function resumeStopped(files: File[], id: string | null) {
    const [first, ...others] = files;
    if (id !== null && first) void transfer.resumeUpload(first, id);
    const { changed, unknown } =
      id === null
        ? transfer.resumeSame(files)
        : { changed: [], unknown: others.map((file) => file.name) };
    const tell = (key: string, title: string, text: string) =>
      notices.show({ key, variant: 'info', title, text, dismissible: true });
    if (changed.length > 0)
      tell(
        'resume-changed',
        'Not sent: the size or date differs from the stopped upload.',
        `${changed.join(', ')}. To upload a changed file from the start, use Select file on its row.`,
      );
    if (unknown.length > 0)
      tell('resume-unmatched', 'No stopped upload has that name.', unknown.join(', '));
  }

  function dropped(event: DragEvent) {
    // Also where nothing can be uploaded: the browser would open the file in place of the page.
    event.preventDefault();
    dragging = false;
    if (editable) void uploadDropped(droppedOf(event.dataTransfer));
  }

  /** Files and folders dropped on the page; a dropped empty folder is created too. */
  async function uploadDropped(drop: Dropped) {
    if (drop.files.length === 0 && drop.folders.length === 0) return;
    // Reading a large folder takes a while; the files go where they were dropped, whatever is open by then.
    const target = openFolder();
    let read: DropRead;
    try {
      read = await readDropped(drop, MAX_SELECTION_FILES);
    } catch (cause) {
      console.error('The dropped items could not be read.', cause);
      uploadError = 'The dropped items could not be read. Try again, or pick them with Upload.';
      return;
    }
    if (read.kind === 'tooMany') {
      uploadError = tooManyFilesText(read.count, MAX_SELECTION_FILES);
      return;
    }
    await upload(read.sources, read.emptyFolders, target);
  }
</script>

{#snippet back()}
  <Button variant="primary" onclick={() => navigate('/shared')}>Back to Shared with me</Button>
{/snippet}

<AppShell>
  <div
    class="flex flex-1 flex-col gap-5 rounded-card {dragging
      ? 'outline-2 outline-dashed outline-action'
      : ''}"
    role="region"
    aria-label={shareId === null ? 'Files' : 'Shared folder'}
    ondragover={(event) => {
      event.preventDefault();
      dragging = editable;
    }}
    ondragleave={() => (dragging = false)}
    ondrop={dropped}
    oncontextmenu={onblank}
  >
    <!-- The container of ToolbarButton's width query; above the list, so that a caption is not covered. -->
    <div class="@container relative z-20 flex flex-wrap items-center gap-3">
      {#if folderStore.trail.length > 0}
        <Breadcrumb trail={folderStore.trail} {shareId} />
      {:else}
        <h1 class="min-w-0 flex-1 text-h1">{shareId === null ? 'Files' : 'Shared with me'}</h1>
      {/if}
      <div
        class="inline-flex rounded-control border border-line bg-raised p-0.5"
        role="group"
        aria-label="View"
      >
        <button
          type="button"
          aria-label="List view"
          aria-pressed={viewPreference.mode === 'list'}
          class="grid size-8 place-items-center rounded-control {viewPreference.mode === 'list'
            ? 'bg-action-subtle text-action-on-subtle'
            : 'text-ink-2 hover:bg-hover'}"
          onclick={() => viewPreference.set('list')}
          ><List class="size-4" aria-hidden="true" /></button
        >
        <button
          type="button"
          aria-label="Photo grid"
          aria-pressed={viewPreference.mode === 'grid'}
          class="grid size-8 place-items-center rounded-control {viewPreference.mode === 'grid'
            ? 'bg-action-subtle text-action-on-subtle'
            : 'text-ink-2 hover:bg-hover'}"
          onclick={() => viewPreference.set('grid')}
          ><LayoutGrid class="size-4" aria-hidden="true" /></button
        >
      </div>
      {#if editable}
        <ToolbarButton
          icon={FolderPlus}
          label="New folder"
          variant="secondary"
          disabled={folderStore.folder === null}
          disabledReason="Open a folder first."
          onclick={() => (creating = 'folder')}
        />
        <ToolbarButton
          icon={Upload}
          label="Upload files"
          variant="primary"
          disabled={folderStore.folder === null}
          disabledReason="Open a folder first."
          onclick={() => openPicker()}
        />
        <ToolbarButton
          icon={FolderUp}
          label="Upload folder"
          variant="secondary"
          disabled={folderStore.folder === null}
          disabledReason="Open a folder first."
          onclick={() => folderPicker?.click()}
        />
      {/if}
      {#key pickKey}
        <input
          bind:this={picker}
          type="file"
          multiple
          class="sr-only"
          tabindex="-1"
          aria-label="Choose files to upload"
          onchange={picked}
        />
        <input
          bind:this={folderPicker}
          type="file"
          multiple
          webkitdirectory
          class="sr-only"
          tabindex="-1"
          aria-label="Choose a folder to upload"
          onchange={pickedFolder}
        />
      {/key}
    </div>

    {#if share && folderStore.status !== 'ended'}
      <p class="text-small text-ink-2">
        Shared by {share.owner_name} · {ACCESS_TEXT[share.role]}
      </p>
    {/if}
    {#if stopped.length > 0}
      <Banner variant="info">
        <strong class="font-bold"
          >{stopped.length}
          {stopped.length === 1 ? 'upload' : 'uploads'} stopped when the tab closed.</strong
        >
        Select the same {stopped.length === 1 ? 'file' : 'files'} again to continue; only the missing
        parts are sent.
        {#snippet action()}
          <Button size="sm" onclick={() => openPicker({ id: null })}>
            Select {stopped.length === 1 ? 'file' : 'files'}
          </Button>
        {/snippet}
      </Banner>
    {/if}
    {#if uploadError}
      <Banner variant="danger">
        <strong class="font-bold">Nothing was uploaded.</strong>
        {uploadError}
      </Banner>
    {/if}

    {#if folderStore.status === 'ended'}
      <div class="rounded-card border border-line bg-raised" role="status">
        {#if folderStore.endedBy === 'share'}
          <EmptyState title="This folder is not shared with you any more" action={back}>
            The share has ended, so its files cannot be opened here.
          </EmptyState>
        {:else}
          <EmptyState title="This folder is not available any more" action={back}>
            It was deleted or moved, or it is not shared with you any more.
          </EmptyState>
        {/if}
      </div>
    {:else if folderStore.status === 'failed'}
      <Banner variant="danger">
        <strong class="font-bold">This folder could not be loaded.</strong>
        {#snippet action()}
          <Button size="sm" onclick={() => folderStore.open(folderId, shareId)}>Retry</Button>
        {/snippet}
      </Banner>
    {:else if folderStore.status !== 'ready' || (grid && !folderStore.foldersReady)}
      <div aria-busy="true" aria-label="Loading the folder">
        <table class="w-full table-fixed border-collapse">
          <tbody>
            {#each [1, 2, 3, 4, 5] as row (row)}
              <SkeletonRow />
            {/each}
          </tbody>
        </table>
      </div>
    {:else if folderStore.items.length === 0}
      <div class="rounded-card border border-line bg-raised">
        {#if editable}
          <EmptyState title="This folder is empty">
            Drop files here or upload them.
            {#if shareId === null}
              For large folders, the desktop app syncs faster and keeps them up to date.
            {/if}
            {#snippet action()}
              <Button variant="primary" onclick={() => openPicker()}>
                <Upload class="size-4" aria-hidden="true" />Upload files
              </Button>
            {/snippet}
          </EmptyState>
        {:else}
          <EmptyState title="This folder is empty">New files appear here by themselves.</EmptyState>
        {/if}
      </div>
    {:else}
      {#if grid}
        {#if editable}<SelectionBar {selection} loaded={shown} />{/if}
        <FileGrid
          items={shown}
          {more}
          onmore={() => void folderStore.loadMore()}
          onopen={open}
          onmenu={(place) => (menu = place)}
          {selection}
        />
      {:else}
        {#if editable}<SelectionBar {selection} loaded={folderStore.items} />{/if}
        <FileList
          items={folderStore.items}
          {more}
          onmore={() => void folderStore.loadMore()}
          onopen={open}
          onmenu={(place) => (menu = place)}
          {selection}
        />
      {/if}
      {#if folderStore.moreFailed}
        <div class="flex items-center justify-center gap-3">
          <p class="text-small font-semibold text-danger" role="alert">
            The next page could not be loaded.
          </p>
          <Button size="sm" loading={folderStore.loadingMore} onclick={() => folderStore.loadMore()}
            >Try again</Button
          >
        </div>
      {/if}
    {/if}
  </div>

  {#if opened}
    <Lightbox
      node={opened}
      sequence={viewable}
      onshow={show}
      onmore={() => {
        if (more) void folderStore.loadMore();
      }}
      onclose={() => (opened = null)}
    />
  {/if}
  {#if editing}
    <FileEditor
      node={editing.node}
      shareId={editing.shareId}
      onclose={() => {
        editing = null;
        // A session that ended while the editor held the page stopped live updates; a running client ignores this.
        realtime.start();
      }}
    />
  {/if}
  {#if menu && menuNodes.length > 0 && folderStore.status === 'ready'}
    {#key menu}
      <ContextMenu
        nodes={menuNodes}
        place={menu}
        shareId={folderStore.shareId}
        onopen={open}
        onclose={() => (menu = null)}
      />
    {/key}
  {/if}
  <NewItems
    bind:place={blankMenu}
    bind:kind={creating}
    oncreated={(node) => selection.only(node.node_id, true)}
  />
  <RowDialogs />
  {#snippet panel()}
    <TransfersPanel onselect={(id) => openPicker({ id })} />
  {/snippet}
</AppShell>
