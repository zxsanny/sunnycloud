<script lang="ts">
  import Menu from '@lucide/svelte/icons/menu';
  import X from '@lucide/svelte/icons/x';
  import { onMount, type Snippet } from 'svelte';
  import { api, type Quota } from '$lib/api';
  import { navigate, route } from '$lib/router';
  import { session } from '$lib/session';
  import { BrandMark, modalDialog } from '$lib/ui';
  import { realtime } from '../app/realtime';
  import ConnectionChip from './ConnectionChip.svelte';
  import { isAdmin } from './admin/view';
  import AccountMenu from './shell/AccountMenu.svelte';
  import ShellNav from './shell/ShellNav.svelte';
  import StorageMeter from './shell/StorageMeter.svelte';
  import { provideStorageRefresh } from './shell/storage';

  interface Props {
    children: Snippet;
    /** A floating panel (the transfers panel): a bottom sheet on sm, bottom right from md. */
    panel?: Snippet;
  }

  let { children, panel }: Props = $props();

  let signingOut = $state(false);
  let drawerOpen = $state(false);
  let quota = $state<Quota | null>(null);
  let quotaFailed = $state(false);

  function readQuota() {
    void api.getAccountsMeQuota().then((result) => {
      if (result.ok) quota = result.value;
      else quotaFailed = true;
    });
  }
  provideStorageRefresh(readQuota);
  const admin = $derived(isAdmin(session.account));

  onMount(() => {
    // The role and the name come from the session profile; a page that already read it is not asked again.
    if (session.status === 'idle') void session.load();
    readQuota();
  });

  // Following a link closes the drawer.
  $effect(() => {
    void route.path;
    void route.search;
    drawerOpen = false;
  });

  // The drawer exists on sm only: growing past 768 px (a resize, a rotation) closes it, so no hidden dialog keeps
  // the focus trap while the rail or the sidebar is on screen.
  $effect(() => {
    const md = globalThis.matchMedia?.('(min-width: 768px)');
    if (md === undefined) return;
    const onchange = (event: MediaQueryListEvent) => {
      if (event.matches) drawerOpen = false;
    };
    md.addEventListener('change', onchange);
    return () => md.removeEventListener('change', onchange);
  });

  async function signOut() {
    signingOut = true;
    const done = await session.signOut();
    signingOut = false;
    if (done) navigate('/login');
  }
</script>

<div
  class="min-h-screen bg-page md:grid md:grid-cols-[72px_minmax(0,1fr)] lg:grid-cols-[248px_minmax(0,1fr)]"
>
  <aside
    class="sticky top-0 hidden h-screen flex-col gap-1 overflow-y-auto px-3 py-4 md:flex"
    aria-label="Main"
  >
    <a
      href="/"
      class="mb-6 flex h-10 items-center rounded-control px-3 text-ink no-underline max-lg:justify-center max-lg:px-0"
      aria-label="sunnycloud: Files"
    >
      <BrandMark wordClass="max-lg:sr-only" />
    </a>
    <ShellNav {admin} place="sidebar" />
    <div class="mt-auto pt-4 max-lg:hidden">
      <StorageMeter {quota} failed={quotaFailed} />
    </div>
  </aside>

  <div
    class="flex min-h-screen min-w-0 flex-col bg-surface md:m-2 md:ml-0 md:min-h-[calc(100vh-1rem)] md:rounded-card md:border md:border-line"
  >
    <header class="flex h-16 flex-none items-center gap-2 border-b border-line px-2 md:px-6">
      <button
        type="button"
        class="grid size-11 place-items-center rounded-control text-ink hover:bg-hover md:hidden"
        aria-label="Open navigation"
        aria-expanded={drawerOpen}
        onclick={() => (drawerOpen = true)}
      >
        <Menu class="size-5" aria-hidden="true" />
      </button>
      <a
        href="/"
        class="rounded-control text-ink no-underline md:hidden"
        aria-label="sunnycloud: Files"
      >
        <BrandMark wordClass="max-[400px]:sr-only" />
      </a>
      <div class="flex-1"></div>
      <ConnectionChip state={realtime.state} />
      <AccountMenu account={session.account} {signingOut} onsignout={signOut} />
    </header>
    <!-- A page can fill the height with `flex-1`: the files page takes drops and right clicks below its list too. -->
    <main class="flex flex-1 flex-col">
      <div
        class="mx-auto flex w-full flex-1 max-w-[1440px] flex-col gap-5 px-4 py-6 md:px-6 lg:px-8"
      >
        {@render children()}
      </div>
    </main>
  </div>

  {#if drawerOpen}
    <!-- A click on the scrim closes the drawer; the keyboard closes it with Escape (modalDialog). -->
    <div
      class="fixed inset-0 z-40 bg-overlay md:hidden"
      role="presentation"
      onclick={(event) => {
        if (event.target === event.currentTarget) drawerOpen = false;
      }}
    >
      <div
        class="flex h-full w-[248px] max-w-[85vw] flex-col gap-1 overflow-y-auto bg-page px-3 py-3 shadow-popup"
        role="dialog"
        aria-modal="true"
        aria-label="Navigation"
        tabindex="-1"
        {@attach modalDialog(() => (drawerOpen = false))}
      >
        <div class="mb-4 flex items-center justify-between gap-2 pl-3">
          <BrandMark />
          <button
            type="button"
            class="grid size-11 place-items-center rounded-control text-ink-2 hover:bg-hover"
            aria-label="Close navigation"
            data-autofocus
            onclick={() => (drawerOpen = false)}
          >
            <X class="size-5" aria-hidden="true" />
          </button>
        </div>
        <ShellNav {admin} place="drawer" />
        <div class="mt-auto pt-4">
          <StorageMeter {quota} failed={quotaFailed} />
        </div>
      </div>
    </div>
  {/if}

  {#if panel}
    <div class="fixed inset-x-0 bottom-0 z-20 md:inset-x-auto md:right-6 md:bottom-6 md:w-[420px]">
      {@render panel()}
    </div>
  {/if}
</div>
