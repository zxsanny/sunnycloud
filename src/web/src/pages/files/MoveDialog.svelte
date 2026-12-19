<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Folder from '@lucide/svelte/icons/folder';
  import { onMount } from 'svelte';
  import { api, type NodeView } from '$lib/api';
  import { folderStore } from '$lib/files';
  import { Banner, Button, Modal, Skeleton } from '$lib/ui';
  import { FolderPeople, peopleText, type Member } from './folderPeople';
  import { refusalText, rowRefusals } from './refusals.svelte';

  const PAGE_SIZE = 200;

  /** `nodes`: the rows to move (one from a row menu, or the ticked loaded rows). */
  let {
    nodes,
    onclose,
    onmoved,
    start = folderStore.trail,
    nameOf = (node) =>
      folderStore.shareId === null && node.parent_id === null ? 'Files' : node.name,
    prepare,
  }: {
    nodes: NodeView[];
    onclose: () => void;
    onmoved?: (moved: NodeView[]) => void;
    /** The folders above the open one, from the topmost that can be chosen. The vault page gives its own. */
    start?: NodeView[];
    nameOf?: (node: NodeView) => string;
    /** Runs before a page of folders is shown: the vault page opens their names. */
    prepare?: (nodes: NodeView[]) => Promise<void>;
  } = $props();

  // Within a share an item moves only below the shared folder, so the picker never goes above it.
  const { tree, shareId } = folderStore;
  // The picker starts in the open folder; every step is read from the server by folder id.
  // svelte-ignore state_referenced_locally
  let trail = $state<NodeView[]>(
    start.length > 0 ? [...start] : folderStore.folder ? [folderStore.folder] : [],
  );
  let folders = $state<NodeView[]>([]);
  let next = $state<string | null>(null);
  let status = $state<'loading' | 'ready' | 'failed'>('loading');
  let moving = $state(false);
  // Who may see the moved items in the folder on the page, and could not before; null: it could not be found out.
  let gaining = $state<Member[] | null>([]);
  // Only the owner of a folder knows whom it is shared with. Nothing in the vault can be shared (`prepare`).
  // svelte-ignore state_referenced_locally
  const people = shareId === null && prepare === undefined ? new FolderPeople(api) : null;
  let generation = 0;

  const target = $derived(trail[trail.length - 1] ?? null);
  // svelte-ignore state_referenced_locally
  const source = [...trail];
  // svelte-ignore state_referenced_locally
  const movingIds = new Set(nodes.map((node) => node.node_id));
  const alreadyThere = $derived(
    target !== null && nodes.every((node) => node.parent_id === target.node_id),
  );
  const title = $derived(
    nodes.length === 1 ? `Move ${nodes[0] ? nameOf(nodes[0]) : ''}` : `Move ${nodes.length} items`,
  );

  onMount(() => {
    if (target === null) void openRoot();
    else void load(target, null);
  });

  async function openRoot() {
    const root = await api.getNodesRoot();
    if (!root.ok) {
      status = 'failed';
      return;
    }
    trail = [root.value];
    await load(root.value, null);
  }

  /** One page of the children of `folder`; only folders are targets, and never a folder that is being moved. */
  async function load(folder: NodeView, after: string | null) {
    const run = (generation += 1);
    if (after === null) {
      status = 'loading';
      folders = [];
      next = null;
    }
    // The button waits for both answers: nobody moves an item before the dialog says who will see it.
    const [page, found] = await Promise.all([
      tree.getNodeChildren(folder.node_id, after, PAGE_SIZE),
      people?.gaining(source, trail) ?? [],
    ]);
    if (page.ok) await prepare?.(page.value.items);
    if (run !== generation) return;
    gaining = found;
    if (!page.ok) {
      status = 'failed';
      return;
    }
    const known = new Set(folders.map((item) => item.node_id));
    const fresh = page.value.items.filter(
      (item) =>
        item.kind === 'folder' &&
        item.state === 'live' &&
        // Nothing moves into the vault from Files: it is encrypted in the browser on the vault page.
        (prepare !== undefined || !item.vault) &&
        !movingIds.has(item.node_id) &&
        !known.has(item.node_id),
    );
    folders = [...folders, ...fresh];
    next = page.value.next;
    status = 'ready';
  }

  function enter(folder: NodeView) {
    trail = [...trail, folder];
    void load(folder, null);
  }

  function back(at: number) {
    trail = trail.slice(0, at + 1);
    const folder = trail[at];
    if (folder) void load(folder, null);
  }

  async function move() {
    if (target === null || moving) return;
    moving = true;
    const moved: NodeView[] = [];
    // One call per item; a refusal stays next to its row, the rows that moved leave the listing.
    for (const node of nodes) {
      if (node.parent_id === target.node_id) continue;
      const result = await folderStore.moveNode(node, target.node_id);
      if (result.ok) {
        rowRefusals.clear(node.node_id);
        moved.push(node);
      } else {
        rowRefusals.set(node.node_id, refusalText('move', result.error));
      }
    }
    moving = false;
    onmoved?.(moved);
    onclose();
  }
</script>

{#snippet footer()}
  <Button variant="ghost" disabled={moving} onclick={onclose}>Cancel</Button>
  <Button
    variant="primary"
    loading={moving}
    disabled={target === null || alreadyThere || status !== 'ready'}
    disabledReason={alreadyThere ? 'Already in this folder.' : 'Choose a folder first.'}
    onclick={move}
  >
    Move here
  </Button>
{/snippet}

<Modal {title} closeLabel="Close move dialog" {onclose} {footer}>
  <nav aria-label="Move to folder">
    <ol class="flex min-w-0 flex-wrap items-center gap-1 text-small text-ink-2">
      {#each trail as node, at (node.node_id)}
        <li class="flex min-w-0 items-center gap-1">
          {#if at > 0}<ChevronRight class="size-4 flex-none" aria-hidden="true" />{/if}
          {#if at === trail.length - 1}
            <span
              class="truncate font-semibold text-ink"
              aria-current="location"
              title={nameOf(node)}>{nameOf(node)}</span
            >
          {:else}
            <button
              type="button"
              class="truncate rounded-control text-link hover:underline"
              title={nameOf(node)}
              onclick={() => back(at)}>{nameOf(node)}</button
            >
          {/if}
        </li>
      {/each}
    </ol>
  </nav>

  {#if status === 'ready' && gaining === null}
    <Banner variant="warning">It could not be checked who else can see this folder.</Banner>
  {:else if status === 'ready' && gaining && gaining.length > 0}
    <Banner variant="warning">
      <strong class="font-bold">This folder is shared.</strong>
      What you move here will be open to: {peopleText(gaining)}.
    </Banner>
  {/if}

  {#if status === 'failed'}
    <Banner variant="danger">
      <strong class="font-bold">The folders could not be loaded.</strong>
      {#snippet action()}
        <Button size="sm" onclick={() => (target ? load(target, null) : openRoot())}>Retry</Button>
      {/snippet}
    </Banner>
  {:else if status === 'loading'}
    <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading the folders">
      {#each [1, 2, 3] as row (row)}
        <Skeleton class="h-10 w-full" />
      {/each}
    </div>
  {:else if folders.length === 0}
    <p class="text-small text-ink-2">This folder has no folders inside.</p>
  {:else}
    <ul class="flex max-h-80 flex-col overflow-y-auto" aria-label="Folders">
      {#each folders as folder (folder.node_id)}
        <li>
          <button
            type="button"
            class="flex h-10 w-full min-w-0 items-center gap-3 rounded-control px-2 text-left text-row hover:bg-hover"
            title={nameOf(folder)}
            onclick={() => enter(folder)}
          >
            <Folder class="size-4 flex-none text-action" aria-hidden="true" />
            <span class="truncate">{nameOf(folder)}</span>
          </button>
        </li>
      {/each}
    </ul>
    {#if next !== null && target}
      <Button size="sm" onclick={() => target && load(target, next)}>More folders</Button>
    {/if}
  {/if}
</Modal>
