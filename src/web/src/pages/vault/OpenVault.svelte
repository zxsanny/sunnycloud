<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Download from '@lucide/svelte/icons/download';
  import File from '@lucide/svelte/icons/file';
  import Folder from '@lucide/svelte/icons/folder';
  import FolderPlus from '@lucide/svelte/icons/folder-plus';
  import KeyRound from '@lucide/svelte/icons/key-round';
  import LifeBuoy from '@lucide/svelte/icons/life-buoy';
  import Lock from '@lucide/svelte/icons/lock';
  import Upload from '@lucide/svelte/icons/upload';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import { untrack } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { folderStore, sharedVaultHref, vaultHref } from '$lib/files';
  import { formatBytes, formatDate } from '$lib/format';
  import { route } from '$lib/router';
  import { Banner, Button, EmptyState, Modal, Skeleton } from '$lib/ui';
  import { failureText, isTaken, vault } from '$lib/vault';
  import ShareDialog from '../files/ShareDialog.svelte';
  import ChangePassphrase from './ChangePassphrase.svelte';
  import NewRecoveryKey from './NewRecoveryKey.svelte';
  import MoveEntry from './MoveEntry.svelte';
  import NameDialog from './NameDialog.svelte';
  import VaultRowActions from './VaultRowActions.svelte';

  type Dialog =
    | { kind: 'folder' }
    | { kind: 'passphrase' }
    | { kind: 'recovery' }
    | { kind: 'share'; node: NodeView }
    | { kind: 'rename' | 'move'; node: NodeView }
    /** Files whose names the folder has already: the person decides. */
    | { kind: 'taken'; files: globalThis.File[]; taken: string[] };

  const folderId = $derived(route.params.id ?? vault.rootId);
  /** The vault's address: by the vault's id, or of the share it is reached through (ADR-021). */
  const base = $derived(
    vault.shareId === null ? vaultHref(vault.vaultId ?? '') : sharedVaultHref(vault.shareId),
  );
  /** A shared vault: changes only with edit access; the header (passphrase, recovery key) stays the owner's. */
  const editable = $derived(vault.sharedBy === null || vault.sharedBy.canEdit);
  let dialog = $state<Dialog | null>(null);
  let dragging = $state(false);
  let picker: HTMLInputElement | undefined = $state();

  /** Root of the vault first; empty when the address names a folder outside it. */
  const trail = $derived(
    folderStore.trail.slice(folderStore.trail.findIndex((node) => node.node_id === vault.rootId)),
  );
  const inside = $derived(trail[0]?.node_id === vault.rootId);
  const entries = $derived(vault.entriesOf(folderStore.items));
  const complete = $derived(folderStore.status === 'ready' && folderStore.next === null);
  const loading = $derived(!complete || entries.length < folderStore.items.length);
  const atTop = $derived(folderStore.folder?.node_id === vault.rootId);
  const empty = $derived(atTop && complete && folderStore.items.length === 0);
  const title = $derived(
    folderStore.folder === null || folderStore.folder.node_id === vault.rootId
      ? (trail[0]?.name ?? 'Vault')
      : nameOf(folderStore.folder),
  );

  function nameOf(node: NodeView): string {
    // The vault's own folder is the one name that the server can read.
    if (node.node_id === vault.rootId) return node.name;
    return vault.labelOf(node) ?? 'A name that cannot be read';
  }

  $effect(() => {
    const id = folderId;
    untrack(() => void folderStore.open(id, vault.shareId));
  });

  // The server pages by sealed names, which says nothing of the real order, so a folder is read to its end.
  $effect(() => {
    if (folderStore.next !== null && !folderStore.loadingMore && !folderStore.moreFailed)
      void folderStore.loadMore();
  });

  $effect(() => {
    void vault.openNames([...folderStore.items, ...trail.slice(1)]);
  });

  function add(files: globalThis.File[]) {
    // A vault shared to view takes nothing: files dropped on it are ignored.
    if (!editable) return;
    const folder = inside ? folderStore.folder : null;
    if (folder === null) return vault.refuseFiles(files);
    const taken = files.map((file) => file.name).filter((name) => isTaken(entries, name));
    if (taken.length > 0) dialog = { kind: 'taken', files, taken };
    else vault.addFiles(files, folder.node_id);
  }

  function addAnyway(files: globalThis.File[]) {
    dialog = null;
    if (folderStore.folder) vault.addFiles(files, folderStore.folder.node_id);
    else vault.refuseFiles(files);
  }

  function picked(event: Event & { currentTarget: HTMLInputElement }) {
    const files = [...(event.currentTarget.files ?? [])];
    event.currentTarget.value = '';
    add(files);
  }

  function dropped(event: DragEvent) {
    event.preventDefault();
    dragging = false;
    add([...(event.dataTransfer?.files ?? [])]);
  }

  async function createFolder(name: string): Promise<string | null> {
    const sealed = await vault.sealFolderName(name);
    if (!sealed.ok) return failureText(sealed.failure);
    const made = await folderStore.createFolder(sealed.value);
    return made.ok ? null : 'The folder could not be created.';
  }

  async function rename(node: NodeView, name: string): Promise<string | null> {
    const sealed = await vault.sealNewName(node, name);
    if (!sealed.ok) return failureText(sealed.failure);
    const done = await folderStore.renameNode(node, sealed.value);
    return done.ok ? null : 'The item could not be renamed.';
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="flex flex-1 flex-col gap-5 {dragging ? 'rounded-card outline-2 outline-action' : ''}"
  ondragover={(event) => {
    event.preventDefault();
    dragging = true;
  }}
  ondragleave={() => (dragging = false)}
  ondrop={dropped}
>
  {#if inside}
    <nav aria-label="Breadcrumb">
      <ol class="flex min-w-0 flex-wrap items-center gap-1 text-small text-ink-2">
        <li><a class="text-link hover:underline" href="/vaults">Vaults</a></li>
        {#each trail as node, at (node.node_id)}
          <li class="flex min-w-0 items-center gap-1">
            <ChevronRight class="size-4 flex-none" aria-hidden="true" />
            {#if at === trail.length - 1}
              <span class="truncate font-semibold text-ink" aria-current="page">{nameOf(node)}</span
              >
            {:else}
              <a
                class="truncate text-link hover:underline"
                href={at === 0 ? base : `${base}/${node.node_id}`}>{nameOf(node)}</a
              >
            {/if}
          </li>
        {/each}
      </ol>
    </nav>
  {/if}

  <div class="flex flex-wrap items-center gap-3">
    <h1 class="min-w-0 flex-1 basis-full truncate text-h1 sm:basis-auto" {title}>{title}</h1>
    {#if editable}
      <Button disabled={!inside} onclick={() => (dialog = { kind: 'folder' })}>
        <FolderPlus class="size-5" aria-hidden="true" />New folder
      </Button>
      <Button variant="primary" disabled={!inside} onclick={() => picker?.click()}>
        <Upload class="size-5" aria-hidden="true" />Add files
      </Button>
    {/if}
    <Button
      disabled={!inside || empty || vault.zip.active}
      title="Download everything in the vault as one zip file"
      onclick={() => void vault.downloadAll()}
    >
      <Download class="size-5" aria-hidden="true" />Download all
    </Button>
    <Button onclick={() => vault.lock()}><Lock class="size-5" aria-hidden="true" />Lock</Button>
    {#if vault.sharedBy === null}
      <Button disabled={!inside} onclick={() => (dialog = { kind: 'share', node: trail[0]! })}>
        <UserPlus class="size-5" aria-hidden="true" />Share
      </Button>
      <Button variant="ghost" onclick={() => (dialog = { kind: 'passphrase' })}>
        <KeyRound class="size-5" aria-hidden="true" />Change the passphrase
      </Button>
      <Button variant="ghost" onclick={() => (dialog = { kind: 'recovery' })}>
        <LifeBuoy class="size-5" aria-hidden="true" />Make a new recovery key
      </Button>
    {/if}
    <input bind:this={picker} type="file" multiple hidden onchange={picked} data-vault-picker />
  </div>

  {#if folderStore.status === 'failed' || folderStore.moreFailed}
    <Banner variant="danger">
      <strong class="font-bold">The folder could not be loaded.</strong>
      {#snippet action()}
        <Button size="sm" onclick={() => folderStore.open(folderId, vault.shareId)}>Retry</Button>
      {/snippet}
    </Banner>
  {:else if loading}
    <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading the folder">
      {#each [1, 2, 3] as row (row)}<Skeleton class="h-12 w-full" />{/each}
    </div>
  {:else if entries.length === 0}
    <EmptyState title="Nothing here yet">
      Add files with the button, or drop them on this page. They are encrypted before they are sent.
    </EmptyState>
  {:else}
    <div class="rounded-card border border-line bg-raised">
      <table class="w-full table-fixed border-collapse" aria-label="Files in {title}">
        <thead>
          <tr class="h-10 border-b border-line text-left text-small text-ink-2">
            <th class="px-3 font-[650]" scope="col">Name</th>
            <th class="hidden w-28 px-3 font-[650] sm:table-cell" scope="col">Size</th>
            <th class="hidden w-36 px-3 font-[650] md:table-cell" scope="col">Changed</th>
            <th class="w-14"><span class="sr-only">Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {#each entries as { node, label } (node.node_id)}
            <tr class="h-[52px] border-b border-line last:border-b-0 hover:bg-hover">
              <td class="px-3">
                <div class="flex min-w-0 items-center gap-3">
                  {#if label === null}
                    <CircleAlert class="size-5 flex-none text-ink-3" aria-hidden="true" />
                    <span class="min-w-0">
                      <span class="block truncate text-row">A name that cannot be read</span>
                      <span class="block truncate text-small text-ink-2"
                        >Changed or damaged on the server. It cannot be opened.</span
                      >
                    </span>
                  {:else if node.kind === 'folder'}
                    <Folder class="size-5 flex-none text-action" aria-hidden="true" />
                    <a
                      class="truncate text-row hover:underline"
                      href="{base}/{node.node_id}"
                      title={label}>{label}</a
                    >
                  {:else}
                    <File class="size-5 flex-none text-ink-2" aria-hidden="true" />
                    <button
                      type="button"
                      class="truncate text-left text-row hover:underline"
                      title="Download {label}"
                      onclick={() => vault.download(node)}>{label}</button
                    >
                  {/if}
                </div>
              </td>
              <td class="hidden px-3 text-small text-ink-2 sm:table-cell"
                >{node.size === null || node.size === undefined ? '–' : formatBytes(node.size)}</td
              >
              <td class="hidden px-3 text-small text-ink-2 md:table-cell"
                >{formatDate(node.updated_at) || '–'}</td
              >
              <td class="px-2">
                <VaultRowActions
                  {node}
                  {label}
                  {editable}
                  onrename={() => (dialog = { kind: 'rename', node })}
                  onmove={() => (dialog = { kind: 'move', node })}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  <!-- Room to scroll the last rows out from under the panel at the bottom right. -->
  <p class="text-small text-ink-2 {vault.jobs.length > 0 || vault.zip.run ? 'pb-96' : ''}">
    {#if vault.sharedBy}
      {vault.sharedBy.owner} shares this vault with you{vault.sharedBy.canEdit
        ? ': what you add uses their storage'
        : ' to view'}.
    {/if}
    The vault locks when you press Lock, and when you leave, close or reload this page.
  </p>
</div>

{#if dialog?.kind === 'folder'}
  <NameDialog
    title="New folder"
    action="Create"
    taken={(name) => isTaken(entries, name)}
    save={createFolder}
    onclose={() => (dialog = null)}
  />
{:else if dialog?.kind === 'rename'}
  {@const node = dialog.node}
  <NameDialog
    title="Rename"
    action="Rename"
    start={vault.plainNameOf(node)}
    taken={(name) => isTaken(entries, name, node.node_id)}
    save={(name) => rename(node, name)}
    onclose={() => (dialog = null)}
  />
{:else if dialog?.kind === 'move'}
  <MoveEntry node={dialog.node} {trail} onclose={() => (dialog = null)} />
{:else if dialog?.kind === 'passphrase'}
  <ChangePassphrase onclose={() => (dialog = null)} />
{:else if dialog?.kind === 'share'}
  <ShareDialog node={dialog.node} onclose={() => (dialog = null)} />
{:else if dialog?.kind === 'recovery'}
  <NewRecoveryKey onclose={() => (dialog = null)} />
{:else if dialog?.kind === 'taken'}
  {@const { files, taken } = dialog}
  <Modal title="The folder has these names already" width={560} onclose={() => (dialog = null)}>
    <p>
      {taken.slice(0, 5).join(', ')}{taken.length > 5 ? ` and ${taken.length - 5} more` : ''}. The
      server cannot compare names in the vault, so both would be listed with the same name.
    </p>
    {#snippet footer()}
      <Button variant="ghost" onclick={() => (dialog = null)}>Cancel</Button>
      <Button onclick={() => addAnyway(files)}>Add them anyway</Button>
      <Button
        variant="primary"
        onclick={() => addAnyway(files.filter((file) => !taken.includes(file.name)))}
        >Skip these names</Button
      >
    {/snippet}
  </Modal>
{/if}
