<script lang="ts">
  import File from '@lucide/svelte/icons/file';
  import Folder from '@lucide/svelte/icons/folder';
  import Lock from '@lucide/svelte/icons/lock';
  import { onDestroy, onMount } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { formatBytes } from '$lib/format';
  import { archiveFailureText, transfer, type ArchiveFailure, type ZipEntry } from '$lib/transfer';
  import { Banner, Button, Field, Modal, ProgressBar } from '$lib/ui';
  import { canEdit } from '../access.svelte';
  import { refusalText } from '../refusals.svelte';
  import { planExtraction, rowsOf, type ZipRow } from './extract';
  import { remoteZip } from './remoteZip';
  import { makeNewFolder } from './target';

  /** What is in a zip, and taking all or some of it out (AZ-4933). */
  let { node, shareId, onclose }: { node: NodeView; shareId: string | null; onclose: () => void } =
    $props();

  /** Lines drawn at first and with each "Show more". */
  const STEP = 200;

  let entries = $state.raw<ZipEntry[] | null>(null);
  let folder = $state('');
  let chosen = $state.raw<ZipRow[]>([]);
  let limit = $state(STEP);
  let password = $state('');
  let passwordError = $state<string>();
  let failure = $state<string | null>(null);
  /** 0 to 1 while something is unpacked. */
  let part = $state<number | null>(null);
  let work = new AbortController();

  // A file that is shared on its own has no folder here to put files into.
  const editable = $derived(canEdit(shareId) && !!node.parent_id);
  const rows = $derived(entries === null ? [] : rowsOf(entries, folder));
  const trail = $derived(folder === '' ? [] : folder.split('/'));
  /** Nothing chosen means everything in the zip. */
  const plan = $derived(
    entries === null
      ? null
      : chosen.length > 0
        ? planExtraction(entries, folder, chosen, node.name)
        : planExtraction(entries, '', rowsOf(entries, ''), node.name),
  );
  const locked = $derived(plan?.entries.some((entry) => entry.encrypted) === true);
  const size = $derived(plan?.entries.reduce((sum, entry) => sum + entry.size, 0) ?? 0);
  const single = $derived(chosen.length === 1 && chosen[0]?.folder === false);

  onMount(() => void read());
  onDestroy(() => work.abort());

  async function read() {
    const listed = await transfer.archives.list(remoteZip(node, shareId), work.signal);
    if (listed.ok) entries = listed.value;
    else failure = archiveFailureText(listed.reason, listed.path);
  }

  function enter(path: string) {
    folder = path;
    chosen = [];
    limit = STEP;
  }

  function toggle(row: ZipRow) {
    chosen = chosen.some(({ path }) => path === row.path)
      ? chosen.filter(({ path }) => path !== row.path)
      : [...chosen, row];
  }

  function refuse(reason: ArchiveFailure, path?: string) {
    if (reason === 'Cancelled') return;
    if (reason === 'WrongPassword' || reason === 'NeedsPassword')
      passwordError = archiveFailureText(reason);
    else failure = archiveFailureText(reason, path);
  }

  async function unpack() {
    if (plan === null || part !== null) return null;
    failure = null;
    passwordError = undefined;
    if (locked && password === '') {
      refuse('NeedsPassword');
      return null;
    }
    work = new AbortController();
    part = 0;
    const made = await transfer.archives.unzip(
      {
        zip: remoteZip(node, shareId),
        entries: plan.entries.map(({ at }) => at),
        password: locked ? password : null,
      },
      work.signal,
      (done) => (part = done),
    );
    // It goes on until the files are handed on: a second click must not extract them twice.
    if (made.ok) return made.value;
    part = null;
    refuse(made.reason, made.path);
    return null;
  }

  async function extract() {
    const parent = node.parent_id;
    const going = plan;
    const made = await unpack();
    if (made === null || going === null || !parent) return;
    let target = parent;
    if (going.into !== null) {
      const folderMade = await makeNewFolder(parent, shareId, going.into);
      if (!folderMade.ok) {
        made.drop();
        part = null;
        failure = refusalText('create', folderMade.error);
        return;
      }
      target = folderMade.value.node_id;
    }
    const inside = (path: string) => path.slice(going.strip.length);
    const { files, folders } = made.value;
    const queued = await transfer.enqueueUpload(
      files.map(({ file, relativePath = '' }) => ({ file, relativePath: inside(relativePath) })),
      target,
      folders.map(inside).filter((path) => path !== ''),
      shareId,
      { released: made.drop },
    );
    if (queued.ok) {
      onclose();
      return;
    }
    made.drop();
    part = null;
    failure = queued.error.text;
  }

  async function download() {
    const made = await unpack();
    if (made === null) return;
    part = null;
    const file = made.value.files[0]?.file;
    if (file) transfer.saveMade(file, made.drop);
  }

  /** While it unpacks only Cancel ends it: Escape would throw the work away. */
  function close() {
    if (part === null) onclose();
  }
</script>

{#snippet footer()}
  {#if part !== null}
    <Button variant="ghost" onclick={() => work.abort()}>Cancel</Button>
  {:else}
    <Button variant="ghost" onclick={onclose}>Close</Button>
    {#if single}
      <Button onclick={download}>Download</Button>
    {/if}
    {#if editable && entries !== null && entries.length > 0}
      <Button variant="primary" onclick={extract}>
        {chosen.length === 0
          ? 'Extract all'
          : `Extract ${chosen.length} ${chosen.length === 1 ? 'item' : 'items'}`}
      </Button>
    {/if}
  {/if}
{/snippet}

<Modal title={node.name} onclose={close} {footer}>
  {#if failure}
    <Banner variant="danger">{failure}</Banner>
  {/if}
  {#if entries === null}
    {#if !failure}<p class="text-row text-ink-2" role="status">Reading the zip…</p>{/if}
  {:else if entries.length === 0}
    <p class="text-row text-ink-2">This zip is empty.</p>
  {:else}
    <div class="flex flex-col gap-3">
      <nav class="flex flex-wrap items-center gap-1 text-small" aria-label="Folder in the zip">
        <button
          type="button"
          class="rounded-control px-1 hover:bg-hover"
          disabled={part !== null}
          onclick={() => enter('')}>{node.name}</button
        >
        {#each trail as name, depth (depth)}
          <span aria-hidden="true">/</span>
          <button
            type="button"
            class="rounded-control px-1 hover:bg-hover"
            disabled={part !== null}
            onclick={() => enter(trail.slice(0, depth + 1).join('/'))}>{name}</button
          >
        {/each}
      </nav>
      <ul
        class="flex max-h-80 flex-col divide-y divide-line overflow-auto rounded-card border border-line"
        aria-label="In the zip"
      >
        {#each rows.slice(0, limit) as row (row.path)}
          <li class="flex items-center gap-3 px-3 py-2">
            <input
              type="checkbox"
              class="size-4 flex-none accent-action"
              aria-label="Select {row.name}"
              disabled={part !== null}
              checked={chosen.some(({ path }) => path === row.path)}
              onchange={() => toggle(row)}
            />
            {#if row.folder}
              <Folder class="size-4 flex-none text-ink-2" aria-hidden="true" />
              <button
                type="button"
                class="min-w-0 flex-1 truncate text-left text-row hover:underline"
                title={row.name}
                disabled={part !== null}
                onclick={() => enter(row.path)}>{row.name}</button
              >
            {:else}
              <File class="size-4 flex-none text-ink-2" aria-hidden="true" />
              <span class="min-w-0 flex-1 truncate text-row" title={row.name}>{row.name}</span>
            {/if}
            {#if row.encrypted}
              <Lock class="size-4 flex-none text-ink-2" aria-label="Protected with a password" />
            {/if}
            <span class="flex-none text-small text-ink-2">{formatBytes(row.size)}</span>
          </li>
        {/each}
      </ul>
      {#if rows.length > limit}
        <Button size="sm" onclick={() => (limit += STEP)}>
          Show more ({rows.length - limit} left)
        </Button>
      {/if}
      {#if plan && editable}
        <p class="text-small text-ink-2">
          {formatBytes(size)} unpacked.
          {plan.into === null
            ? 'The file is put beside the zip.'
            : `It goes into a new folder “${plan.into}” beside the zip.`}
        </p>
      {/if}
    </div>
    {#if locked}
      <Field
        label="Password of the zip"
        type="password"
        bind:value={password}
        error={passwordError}
        disabled={part !== null}
        autocomplete="off"
        helper="It stays in this browser and is not saved."
      />
    {/if}
    {#if part !== null}
      <ProgressBar value={part * 100} label="Unpacking" />
    {/if}
  {/if}
</Modal>
