<script lang="ts">
  import { route } from '$lib/router';
  import { ADMIN, SECTIONS, type NavItem } from './nav';

  interface Props {
    /** Admin items are shown only for the admin role. */
    admin: boolean;
    /** In the sidebar the labels hide on md, where the sidebar is the 72 px icon rail; the drawer always shows them. */
    place: 'sidebar' | 'drawer';
  }

  let { admin, place }: Props = $props();

  const rail = $derived(place === 'sidebar');
</script>

{#snippet item(entry: NavItem)}
  {@const current = entry.current(route.path, route.query)}
  <a
    href={entry.href}
    aria-current={current ? 'page' : undefined}
    title={rail ? entry.label : undefined}
    class="relative flex items-center gap-3 rounded-control px-3 text-row font-semibold no-underline {rail
      ? 'h-10 max-lg:justify-center max-lg:px-0'
      : 'h-11'} {current
      ? 'bg-action-subtle font-bold text-action-on-subtle before:absolute before:inset-y-2 before:-left-3 before:w-[3px] before:rounded-r-[3px] before:bg-sun'
      : 'text-ink-2 hover:bg-hover hover:text-ink'}"
  >
    <entry.icon class="size-5 flex-none" aria-hidden="true" />
    <span class={rail ? 'max-lg:sr-only' : ''}>{entry.label}</span>
  </a>
{/snippet}

<nav class="flex flex-col gap-1" aria-label="Sections">
  {#each SECTIONS as entry (entry.href)}
    {@render item(entry)}
  {/each}
</nav>
{#if admin}
  <p
    class="mx-3 mt-4 mb-1 text-label text-ink-2 uppercase {rail ? 'max-lg:sr-only' : ''}"
    aria-hidden="true"
  >
    Admin
  </p>
  {#if rail}<hr class="mx-2 my-3 border-line lg:hidden" />{/if}
  <nav class="flex flex-col gap-1" aria-label="Admin">
    {#each ADMIN as entry (entry.href)}
      {@render item(entry)}
    {/each}
  </nav>
{/if}
