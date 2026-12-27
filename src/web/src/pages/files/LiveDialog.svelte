<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import X from '@lucide/svelte/icons/x';
  import { onMount, type Snippet } from 'svelte';
  import { api, type NodeView } from '$lib/api';
  import { contentUrl, folderStore, noticeIfOffline } from '$lib/files';
  import type { LiveConnection, LiveEnd, LiveOptions, SaveTrouble } from '$lib/live';
  import { guardLeave } from '$lib/router';
  import { transfer } from '$lib/transfer';
  import { Banner, Button, modalDialog } from '$lib/ui';
  import { letterOf } from './keys';
  import type { SealedFile } from './sealedFile';

  /** The window around a file that several people edit at once; what is in it, the kind of file decides. */
  interface Props {
    node: NodeView;
    /** The share that gives access to the file; null for the person's own. */
    shareId?: string | null;
    onclose: () => void;
    /** Brings the page behind the editor up to date. */
    onsaved?: () => void;
    /** Loads the editor's code and connects. */
    start: (options: LiveOptions) => Promise<LiveConnection>;
    /** Tests give a socket of their own. */
    socket?: LiveOptions['socket'];
    /** Set for a file of a vault: its room is on this page, not on the server. */
    sealed?: SealedFile;
    /** Why it ended, where this kind of file has its own words. */
    ended?: Partial<Record<LiveEnd, string>>;
    trouble?: Partial<Record<SaveTrouble, string>>;
    /** As wide as the window. */
    wide?: boolean;
    banners?: Snippet;
    /** Between the banners and the file, while the file is shown. */
    toolbar?: Snippet;
    children: Snippet;
  }

  let {
    node,
    shareId = null,
    onclose,
    onsaved = () => void folderStore.reload(),
    start,
    socket,
    sealed,
    ended = {},
    trouble = {},
    wide = false,
    banners,
    toolbar,
    children,
  }: Props = $props();

  const ENDED: Record<LiveEnd, string> = $derived({
    Gone: 'This file is not there any more, or you no longer have access to it.',
    NotText: 'This file cannot be edited here. Download it to open it.',
    Full: 'Too many people have files open right now. Try again later.',
    Failed: 'The page and the server disagree about a message. Reload the page.',
    NotStored: 'Your last changes could not be saved. Copy them from here before you close.',
    ...ended,
  });
  const TROUBLE: Record<SaveTrouble, string> = $derived({
    NoSpace:
      'There is no space left. Your changes are kept on the server and saved as soon as there is.',
    Gone: 'The file was deleted. Copy from here what you need.',
    Loss: 'Saving would lose a part of the file, so the last good version was kept.',
    Other: 'Your changes are kept on the server, which tries again.',
    ...trouble,
    ...(sealed && {
      NoSpace: 'There is no space left. Your changes are only on this page, which tries again.',
      Gone: 'The file cannot be stored any more: its folder is gone, or you may not change it. Download it to keep your changes.',
      Other: 'Your changes are only on this page, which tries again.',
    }),
  });

  let live = $state.raw<LiveConnection | null>(null);
  let notLoaded = $state(false);
  let discarding = $state(false);
  const drafting = $derived(live?.drafting ?? false);
  const sending = $derived((live?.waiting ?? 0) > 0 || drafting);
  /** Closing now would lose something. Of a file of a vault the server has only what is saved. */
  const waiting = $derived(sending || (sealed?.unsaved ?? false));
  const name = $derived(sealed?.label ?? node.name);
  const others = $derived(live ? [...live.people.values()].map((person) => person.name) : []);
  const status = $derived.by(() => {
    if (!live || live.ended) return '';
    if (!live.online) {
      return waiting
        ? 'Offline. Your changes are kept on this page and sent when the connection is back.'
        : 'Offline. You can go on; changes are sent when the connection is back.';
    }
    if (!live.mayEdit) return 'You can read this file, not change it.';
    if (drafting) return 'Not saved yet.';
    if (sending && !sealed) return 'Sending your changes.';
    if (live.trouble) return '';
    return live.unsaved ? 'Saving.' : 'All changes are saved.';
  });

  async function open() {
    notLoaded = false;
    try {
      const started = await start({
        node,
        shareId,
        store: (content, target) =>
          sealed
            ? // It would go to the server as it is.
              Promise.resolve({ ok: false, error: { code: 'Failed', text: '' } })
            : transfer.saveFile(content, target),
        checkSession: () => api.getAccountsMe(),
        onsaved,
        socket: sealed?.socket ?? socket,
      });
      if (closed) started.close();
      else live = started;
    } catch (cause) {
      console.error('The editor was not loaded.', cause);
      notLoaded = true;
    }
  }

  let closed = false;
  onMount(() => {
    void open();
    const release = guardLeave(() => {
      const stay = waiting;
      discarding = stay;
      if (sealed) void saveNow();
      else if (drafting) void live?.settle();
      return stay;
    });
    return () => {
      clearTimeout(closing);
      closed = true;
      release();
      live?.close();
    };
  });

  /** Closes when what was typed last has arrived, and asks when that takes longer than this. */
  const ARRIVES_MS = 1500;
  let closing = $state<ReturnType<typeof setTimeout>>();
  $effect(() => {
    if (closing === undefined) return;
    if (!waiting) onclose();
    // It asks now, and tries once more meanwhile.
    else if (sealed && live?.trouble) {
      keepEditing();
      discarding = true;
      sealed.save();
    } else if (sealed && !sending) sealed.save();
  });

  async function requestClose() {
    if (!waiting) return onclose();
    if (!drafting && !sealed) return void (discarding = true);
    await live?.settle();
    // It was not possible, and says why.
    if (drafting) return void (discarding = true);
    clearTimeout(closing);
    closing = setTimeout(() => {
      // A file of a vault still closes as soon as it is saved.
      if (!sealed) closing = undefined;
      discarding = true;
    }, ARRIVES_MS);
  }

  function keepEditing() {
    clearTimeout(closing);
    closing = undefined;
    discarding = false;
  }

  async function saveNow() {
    await live?.settle();
    if (sealed) sealed.save();
    else live?.save();
  }

  /** The file on the computer is without the last edits. */
  let older = $state(false);
  async function download(file: SealedFile) {
    await live?.settle();
    older = !(await file.download()) || drafting;
  }

  function keydown(event: KeyboardEvent) {
    // Whoever goes on working does not want the window to close.
    if (
      sealed &&
      closing !== undefined &&
      discarding &&
      !(event.target instanceof HTMLButtonElement)
    )
      keepEditing();
    if (!(event.ctrlKey || event.metaKey) || letterOf(event) !== 's') return;
    event.preventDefault();
    void saveNow();
  }
</script>

<svelte:window
  onkeydown={keydown}
  onbeforeunload={(event) => {
    if (waiting) event.preventDefault();
  }}
/>

<!-- The one cell of the grid is as large as the window: a wide sheet must not make the dialog wider. -->
<div
  class="fixed inset-0 z-40 grid grid-cols-[minmax(0,1fr)] grid-rows-[minmax(0,1fr)] place-items-center bg-overlay p-4"
  role="presentation"
>
  <div
    class="flex h-full {wide ? '' : 'max-h-[90vh]'} w-full {wide
      ? 'max-w-none'
      : 'max-w-[960px]'} flex-col gap-3 rounded-dialog bg-raised p-4 shadow-popup"
    role="dialog"
    aria-modal="true"
    aria-label={name}
    tabindex="-1"
    {@attach modalDialog(() => void requestClose())}
  >
    <header class="flex items-center gap-2">
      <h2 class="min-w-0 flex-1 truncate text-h3" title={name}>{name}</h2>
      {#if others.length > 0}
        <p class="max-w-[40%] truncate text-small text-ink-2" title={others.join(', ')}>
          Also here: {others.join(', ')}
        </p>
      {/if}
      {#if sealed}
        <Button size="sm" variant="ghost" onclick={() => void download(sealed)}>
          <Download class="size-4" aria-hidden="true" />Download
        </Button>
      {:else}
        <a
          class="inline-flex h-8 items-center gap-1.5 rounded-control px-3 text-small font-[650] text-ink hover:bg-hover"
          href={contentUrl(node.node_id, shareId)}
          download={node.name}
          onclick={() => void noticeIfOffline(node.node_id, shareId, node.name)}
        >
          <Download class="size-4" aria-hidden="true" />Download
        </a>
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
    {#if older}
      <Banner variant="info">
        <strong class="font-bold">The downloaded file does not have your last changes.</strong>
        They could not be written into it.
        {#snippet action()}
          <Button size="sm" onclick={() => (older = false)}>OK</Button>
        {/snippet}
      </Banner>
    {/if}
    {#if discarding && waiting}
      <Banner variant="info">
        <strong class="font-bold"
          >{sealed
            ? 'Your last changes are not saved yet.'
            : 'Your last changes have not reached the server.'}</strong
        >
        {#snippet action()}
          <Button size="sm" variant="danger-ghost" onclick={onclose}>Discard changes</Button>
          <Button size="sm" onclick={keepEditing}>Keep editing</Button>
        {/snippet}
      </Banner>
    {/if}
    {#if live?.ended && live.shown}
      <Banner variant="danger">{ENDED[live.ended]}</Banner>
    {:else if live?.trouble}
      <Banner variant="danger">
        <strong class="font-bold">Not saved.</strong>
        {TROUBLE[live.trouble]}
      </Banner>
    {/if}
    {@render banners?.()}
    {#if live?.copied}
      <Banner variant="info">
        This file had changed elsewhere. Nothing was lost: one of the two versions is now a conflict
        copy {shareId !== null && node.parent_id === null
          ? 'in the folder of its owner, where you cannot see it'
          : 'beside it'}.
      </Banner>
    {/if}
    {#if live?.shown}
      {@render toolbar?.()}
      {@render children()}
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
