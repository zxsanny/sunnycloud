<script lang="ts">
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import LogOut from '@lucide/svelte/icons/log-out';
  import User from '@lucide/svelte/icons/user';
  import type { Account } from '$lib/api';
  import { ThemeToggle } from '$lib/ui';
  import { initials } from './nav';

  interface Props {
    account: Account | null;
    signingOut: boolean;
    onsignout: () => void;
  }

  let { account, signingOut, onsignout }: Props = $props();

  let open = $state(false);
  let root: HTMLDivElement | undefined = $state();
  let toggle: HTMLButtonElement | undefined = $state();
  const id = $props.id();
  const name = $derived(account?.display_name.trim() || 'Account');
  const email = $derived(account?.identities.find((identity) => identity.email)?.email ?? null);

  function close(refocus: boolean) {
    open = false;
    if (refocus) toggle?.focus();
  }

  // A click outside or Escape closes the menu (a disclosure, not a modal: the page stays usable).
  $effect(() => {
    if (!open) return;
    const onpointer = (event: PointerEvent) => {
      if (root && event.target instanceof Node && !root.contains(event.target)) close(false);
    };
    const onkey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') close(true);
    };
    document.addEventListener('pointerdown', onpointer);
    document.addEventListener('keydown', onkey);
    return () => {
      document.removeEventListener('pointerdown', onpointer);
      document.removeEventListener('keydown', onkey);
    };
  });
</script>

<div class="relative" bind:this={root}>
  <button
    bind:this={toggle}
    type="button"
    class="inline-flex h-11 items-center gap-2 rounded-control px-1.5 text-small font-[650] text-ink hover:bg-hover md:h-10 md:px-2"
    aria-label="Account menu for {name}"
    aria-expanded={open}
    aria-controls="{id}-menu"
    onclick={() => (open = !open)}
  >
    <span
      class="grid size-8 place-items-center rounded-full bg-sun-fill text-small font-bold text-sun-on"
      aria-hidden="true">{initials(name) || '?'}</span
    >
    <span class="hidden max-w-48 truncate md:inline">{name}</span>
    <ChevronDown class="size-4" aria-hidden="true" />
  </button>
  {#if open}
    <div
      id="{id}-menu"
      class="absolute top-full right-0 z-30 mt-1 flex w-64 flex-col gap-1 rounded-card border border-line bg-raised p-1.5 shadow-popup"
    >
      <div class="px-2.5 py-2">
        <p class="truncate text-row">{name}</p>
        {#if email}<p class="truncate text-small text-ink-2">{email}</p>{/if}
      </div>
      <hr class="border-line" />
      <a
        href="/account"
        class="flex h-11 items-center gap-2.5 rounded-control px-2.5 text-row text-ink no-underline hover:bg-hover md:h-10"
        onclick={() => close(false)}
      >
        <User class="size-5" aria-hidden="true" />Account
      </a>
      <div class="flex items-center justify-between gap-2 px-2.5 py-1">
        <span class="text-small text-ink-2">Theme</span>
        <ThemeToggle />
      </div>
      <hr class="border-line" />
      <button
        type="button"
        class="flex h-11 items-center gap-2.5 rounded-control px-2.5 text-left text-row text-ink hover:bg-hover disabled:cursor-not-allowed disabled:bg-sunken disabled:text-ink-3 md:h-10"
        disabled={signingOut}
        aria-busy={signingOut || undefined}
        onclick={onsignout}
      >
        {#if signingOut}
          <Loader class="size-5 animate-spin motion-reduce:animate-none" aria-hidden="true" />
        {:else}
          <LogOut class="size-5" aria-hidden="true" />
        {/if}
        Sign out
      </button>
    </div>
  {/if}
</div>
