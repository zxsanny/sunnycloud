<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import X from '@lucide/svelte/icons/x';
  import { onMount } from 'svelte';
  import { api, treeOf, type NodeView } from '$lib/api';
  import {
    contentUrl,
    encodeText,
    folderStore,
    noticeIfOffline,
    openText,
    type OpenedText,
  } from '$lib/files';
  import { guardLeave } from '$lib/router';
  import { transfer } from '$lib/transfer';
  import { Banner, Button, modalDialog } from '$lib/ui';

  interface Props {
    node: NodeView;
    /** The share that gives access to the file; null for the person's own. */
    shareId?: string | null;
    onclose: () => void;
    /** Brings the page behind the editor up to date. */
    onsaved?: () => void;
  }

  let {
    node,
    shareId = null,
    onclose,
    onsaved = () => void folderStore.reload(),
  }: Props = $props();

  type Status = 'loading' | 'ready' | Extract<OpenedText, { ok: false }>['reason'];
  const REFUSED = {
    TooLarge: 'This file is too large to edit here (over 2 MB). Download it to open it.',
    NotText: 'This file is not plain text, so it cannot be edited here. Download it to open it.',
  };
  const CONFLICT =
    'This file had changed elsewhere. Your text is saved, and nothing was lost: one of the two versions is now a conflict copy';

  // svelte-ignore state_referenced_locally
  let file = $state(node);
  let status = $state<Status>('loading');
  let text = $state('');
  let saved = $state('');
  let saving = $state(false);
  let discarding = $state(false);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  // What the next save builds on and puts back; no template reads them.
  let baseRevision = '';
  let format = { crlf: false, bom: false };
  const dirty = $derived(text !== saved);
  // Only the file itself was shared: the person does not see the folder it lies in, nor a copy there.
  const alone = $derived(shareId !== null && file.parent_id === null);

  async function load() {
    status = 'loading';
    const opened = await openText(api, node.node_id, shareId);
    if (!opened.ok) {
      status = opened.reason;
      return;
    }
    file = opened.node;
    baseRevision = opened.revisionId;
    format = opened.document;
    text = saved = opened.document.text;
    status = 'ready';
  }

  onMount(() => {
    void load();
    return guardLeave(() => {
      if (dirty) discarding = true;
      return dirty;
    });
  });

  async function save() {
    if (status !== 'ready' || saving || !dirty) return;
    saving = true;
    discarding = false;
    error = null;
    notice = null;
    const sent = text;
    const result = await transfer.saveFile(encodeText({ ...format, text: sent }), {
      shareId,
      // Such a file has no folder to name; its revision says where the text goes.
      parentId: file.parent_id ?? file.node_id,
      name: file.name,
      baseRevision,
    });
    if (result.ok) {
      baseRevision = result.value.revisionId;
      saved = sent;
      if (result.value.conflictCopy) {
        notice = `${CONFLICT} ${alone ? 'in the folder of its owner, where you cannot see it' : 'beside it'}.`;
        const found = await treeOf(api, shareId).getNode(result.value.nodeId);
        if (found.ok) file = found.value;
      }
      onsaved();
    } else {
      error = result.error.text;
    }
    saving = false;
  }

  function requestClose() {
    if (saving) return;
    if (dirty) discarding = true;
    else onclose();
  }

  function keydown(event: KeyboardEvent) {
    if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== 's') return;
    event.preventDefault();
    void save();
  }
</script>

<svelte:window
  onkeydown={keydown}
  onbeforeunload={(event) => {
    if (dirty) event.preventDefault();
  }}
/>

<div class="fixed inset-0 z-40 grid place-items-center bg-overlay p-4" role="presentation">
  <div
    class="flex h-full max-h-[90vh] w-full max-w-[960px] flex-col gap-3 rounded-dialog bg-raised p-4 shadow-popup"
    role="dialog"
    aria-modal="true"
    aria-label={file.name}
    tabindex="-1"
    {@attach modalDialog(() => requestClose())}
  >
    <header class="flex items-center gap-2">
      <h2 class="min-w-0 flex-1 truncate text-h3" title={file.name}>{file.name}</h2>
      <a
        class="inline-flex h-8 items-center gap-1.5 rounded-control px-3 text-small font-[650] text-ink hover:bg-hover"
        href={contentUrl(file.node_id, shareId)}
        download={file.name}
        onclick={() => void noticeIfOffline(file.node_id, shareId, file.name)}
      >
        <Download class="size-4" aria-hidden="true" />Download
      </a>
      {#if status === 'ready'}
        <Button
          size="sm"
          variant="primary"
          loading={saving}
          disabled={!dirty}
          disabledReason="Nothing to save."
          onclick={save}>Save</Button
        >
      {/if}
      <button
        type="button"
        data-autofocus
        class="grid size-8 place-items-center rounded-control text-ink-2 hover:bg-hover"
        aria-label="Close"
        onclick={requestClose}
      >
        <X class="size-4" aria-hidden="true" />
      </button>
    </header>
    {#if discarding && dirty}
      <Banner variant="info">
        <strong class="font-bold">Your changes are not saved.</strong>
        {#snippet action()}
          <Button size="sm" variant="danger-ghost" onclick={onclose}>Discard changes</Button>
          <Button size="sm" onclick={() => (discarding = false)}>Keep editing</Button>
        {/snippet}
      </Banner>
    {/if}
    {#if error}
      <Banner variant="danger">
        <strong class="font-bold">Not saved.</strong>
        {error}
      </Banner>
    {/if}
    {#if notice}
      <Banner variant="info">{notice}</Banner>
    {/if}
    {#if status === 'ready'}
      <textarea
        class="min-h-0 w-full flex-1 resize-none rounded-card border border-line bg-sunken p-3 font-mono text-small text-ink"
        aria-label="Text of {file.name}"
        spellcheck="false"
        autocapitalize="off"
        autocomplete="off"
        bind:value={text}
        {@attach (area: HTMLTextAreaElement) => area.focus()}></textarea>
      <p class="text-small text-ink-2" role="status">
        {dirty ? 'Unsaved changes' : 'No unsaved changes'}
      </p>
    {:else if status === 'loading'}
      <p class="py-10 text-center text-small text-ink-2" role="status">Opening the file.</p>
    {:else if status === 'Failed'}
      <div class="flex flex-col items-center gap-3 py-10">
        <p class="text-small font-semibold text-danger" role="alert">
          The file could not be opened.
        </p>
        <Button size="sm" onclick={load}>Try again</Button>
      </div>
    {:else}
      <p class="py-10 text-center text-small text-ink-2">{REFUSED[status]}</p>
    {/if}
  </div>
</div>
