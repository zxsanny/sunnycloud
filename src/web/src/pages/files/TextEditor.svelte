<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import X from '@lucide/svelte/icons/x';
  import { onMount } from 'svelte';
  import type { Attachment } from 'svelte/attachments';
  import { api, type NodeView } from '$lib/api';
  import { contentUrl, folderStore, noticeIfOffline } from '$lib/files';
  import type { LiveEnd, LiveFile, LiveOptions, TakenBack, TextView } from '$lib/live';
  import { guardLeave } from '$lib/router';
  import { transfer } from '$lib/transfer';
  import { Banner, Button, CopyButton, modalDialog } from '$lib/ui';

  interface Props {
    node: NodeView;
    /** The share that gives access to the file; null for the person's own. */
    shareId?: string | null;
    onclose: () => void;
    /** Brings the page behind the editor up to date. */
    onsaved?: () => void;
    /** Tests give a socket of their own. */
    socket?: LiveOptions['socket'];
  }

  let {
    node,
    shareId = null,
    onclose,
    onsaved = () => void folderStore.reload(),
    socket,
  }: Props = $props();

  const ENDED: Record<LiveEnd, string> = {
    Gone: 'This file is not there any more, or you no longer have access to it.',
    NotText:
      'This file is not plain text, or it is over 2 MB, so it cannot be edited here. Download it to open it.',
    Full: 'Too many people have files open right now. Try again later.',
    Failed: 'The page and the server disagree about a message. Reload the page.',
    NotStored: 'Your last changes could not be saved. Copy them from here before you close.',
  };
  const TAKEN_BACK: Record<TakenBack['why'], string> = {
    TooLarge: 'The file would be over 2 MB with your last changes, so they were taken back.',
    ReadOnly: 'You may only read this file now, so your last changes were taken back.',
  };
  const TROUBLE = {
    NoSpace:
      'There is no space left. The text is kept on the server and saved as soon as there is.',
    Gone: 'The file was deleted. Copy the text from here if you need it.',
    Loss: 'Saving would lose a part of the file, so the last good version was kept.',
    Other: 'The text is kept on the server, which tries again.',
  };

  let live = $state.raw<LiveFile | null>(null);
  let editor: typeof TextView | null = null;
  let notLoaded = $state(false);
  let discarding = $state(false);
  const waiting = $derived((live?.waiting ?? 0) > 0);
  const others = $derived(live ? [...live.people.values()].map((person) => person.name) : []);
  const status = $derived.by(() => {
    if (!live || live.ended) return '';
    if (!live.online) {
      return waiting
        ? 'Offline. Your changes are kept on this page and sent when the connection is back.'
        : 'Offline. You can go on; changes are sent when the connection is back.';
    }
    if (!live.mayEdit) return 'You can read this file, not change it.';
    if (waiting) return 'Sending your changes.';
    return live.unsaved ? 'Saving.' : 'All changes are saved.';
  });

  async function open() {
    notLoaded = false;
    try {
      const { LiveFile, TextView } = await import('$lib/live');
      if (closed) return;
      editor = TextView;
      live = new LiveFile({
        node,
        shareId,
        store: (content, target) => transfer.saveFile(content, target),
        checkSession: () => api.getAccountsMe(),
        onsaved,
        socket,
      });
    } catch (cause) {
      console.error('The editor was not loaded.', cause);
      notLoaded = true;
    }
  }

  let closed = false;
  onMount(() => {
    void open();
    const release = guardLeave(() => {
      if (waiting) discarding = true;
      return waiting;
    });
    return () => {
      closed = true;
      release();
      live?.close();
    };
  });

  /** The editor of the text on the page. It is made anew when the room, and with it the text, is another one. */
  const textView: Attachment<HTMLElement> = (host) => {
    const text = live?.text;
    if (!live || !text || !editor) return;
    const file = live;
    const view = new editor(host, {
      text,
      name: node.name,
      moveCursor: (cursor) => file.moveCursor(cursor),
    });
    view.focus();
    $effect(() => view.setEditable(file.mayEdit));
    $effect(() => view.showPeople(new Map(file.people)));
    return () => view.destroy();
  };

  function requestClose() {
    if (waiting) discarding = true;
    else onclose();
  }

  function keydown(event: KeyboardEvent) {
    if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== 's') return;
    event.preventDefault();
    live?.save();
  }
</script>

<svelte:window
  onkeydown={keydown}
  onbeforeunload={(event) => {
    if (waiting) event.preventDefault();
  }}
/>

<div class="fixed inset-0 z-40 grid place-items-center bg-overlay p-4" role="presentation">
  <div
    class="flex h-full max-h-[90vh] w-full max-w-[960px] flex-col gap-3 rounded-dialog bg-raised p-4 shadow-popup"
    role="dialog"
    aria-modal="true"
    aria-label={node.name}
    tabindex="-1"
    {@attach modalDialog(() => requestClose())}
  >
    <header class="flex items-center gap-2">
      <h2 class="min-w-0 flex-1 truncate text-h3" title={node.name}>{node.name}</h2>
      {#if others.length > 0}
        <p class="max-w-[40%] truncate text-small text-ink-2" title={others.join(', ')}>
          Also here: {others.join(', ')}
        </p>
      {/if}
      <a
        class="inline-flex h-8 items-center gap-1.5 rounded-control px-3 text-small font-[650] text-ink hover:bg-hover"
        href={contentUrl(node.node_id, shareId)}
        download={node.name}
        onclick={() => void noticeIfOffline(node.node_id, shareId, node.name)}
      >
        <Download class="size-4" aria-hidden="true" />Download
      </a>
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
    {#if discarding && waiting}
      <Banner variant="info">
        <strong class="font-bold">Your last changes have not reached the server.</strong>
        {#snippet action()}
          <Button size="sm" variant="danger-ghost" onclick={onclose}>Discard changes</Button>
          <Button size="sm" onclick={() => (discarding = false)}>Keep editing</Button>
        {/snippet}
      </Banner>
    {/if}
    {#if live?.ended && live.text}
      <Banner variant="danger">{ENDED[live.ended]}</Banner>
    {:else if live?.trouble}
      <Banner variant="danger">
        <strong class="font-bold">Not saved.</strong>
        {TROUBLE[live.trouble]}
      </Banner>
    {/if}
    {#if live?.takenBack}
      <Banner variant="info">
        {TAKEN_BACK[live.takenBack.why]}
        {#snippet action()}
          <CopyButton text={live?.takenBack?.text ?? ''} label="Copy the text with them" />
          <Button size="sm" onclick={() => live && (live.takenBack = null)}>Dismiss</Button>
        {/snippet}
      </Banner>
    {/if}
    {#if live?.copied}
      <Banner variant="info">
        This file had changed elsewhere. Nothing was lost: one of the two versions is now a conflict
        copy {shareId !== null && node.parent_id === null
          ? 'in the folder of its owner, where you cannot see it'
          : 'beside it'}.
      </Banner>
    {/if}
    {#if live?.text}
      <div
        class="min-h-0 w-full flex-1 overflow-hidden rounded-card border border-line bg-surface"
        {@attach textView}
      ></div>
      <p class="text-small text-ink-2" role="status">{status}</p>
    {:else if live?.ended}
      <p class="py-10 text-center text-small text-ink-2">{ENDED[live.ended]}</p>
    {:else if notLoaded}
      <div class="flex flex-col items-center gap-3 py-10">
        <p class="text-small font-semibold text-danger" role="alert">
          The file could not be opened.
        </p>
        <Button size="sm" onclick={open}>Try again</Button>
      </div>
    {:else}
      <p class="py-10 text-center text-small text-ink-2" role="status">
        {live?.unreachable ? 'No connection. Trying again.' : 'Opening the file.'}
      </p>
    {/if}
  </div>
</div>
