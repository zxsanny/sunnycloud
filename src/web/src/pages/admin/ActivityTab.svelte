<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type ApiError } from '$lib/api';
  import { formatDateTime } from '$lib/format';
  import { session } from '$lib/session';
  import { Button, EmptyState, Field, Skeleton } from '$lib/ui';
  import SectionError from '../account/SectionError.svelte';
  import { dayRange, KIND_LABELS, KINDS, sentence, type ActivityItem } from './activity';
  import type { AdminUser } from './UserList.svelte';
  import { userName } from './view';

  const SELECT = 'h-10 rounded-control border border-line-strong bg-raised px-3 text-ink';

  let items = $state<ActivityItem[] | null>(null);
  let next = $state<number | null>(null);
  let error = $state<ApiError | null>(null);
  let moreError = $state<ApiError | null>(null);
  let loadingMore = $state(false);
  let people = $state<AdminUser[]>([]);

  let person = $state('');
  let kind = $state('');
  let from = $state('');
  let to = $state('');
  /** Counts the loads: an answer to filters that were changed since is dropped. */
  let latest = 0;

  const filtered = $derived(person !== '' || kind !== '' || from !== '' || to !== '');
  const kept = $derived(session.account?.activity_kept_days);

  function query(before?: number) {
    return {
      ...(person === '' ? {} : { person }),
      ...(kind === '' ? {} : { kind }),
      ...dayRange(from, to),
      ...(before === undefined ? {} : { before }),
    };
  }

  async function load() {
    const mine = ++latest;
    items = null;
    error = null;
    moreError = null;
    loadingMore = false;
    const result = await api.getAdminActivity(query());
    if (mine !== latest) return;
    if (result.ok) {
      items = result.value.items;
      next = result.value.next;
    } else {
      error = result.error;
    }
  }

  async function more() {
    if (next === null) return;
    const mine = latest;
    loadingMore = true;
    moreError = null;
    const result = await api.getAdminActivity(query(next));
    if (mine !== latest) return;
    loadingMore = false;
    if (result.ok) {
      items = [...(items ?? []), ...result.value.items];
      next = result.value.next;
    } else {
      moreError = result.error;
    }
  }

  function clear() {
    person = kind = from = to = '';
    void load();
  }

  onMount(() => {
    void load();
    // Without the names only the person filter is missing, so its failure is not an error of the page.
    void api.getAdminUsers().then((result) => {
      if (result.ok) people = result.value.items;
    });
  });
</script>

<div id="activity-panel" role="tabpanel" aria-labelledby="activity-tab" class="flex flex-col gap-4">
  <p class="text-small text-ink-2">
    Sign-ins, sharing, public links and what administrators did{kept
      ? `, for the last ${kept} days`
      : ''}. File names and what people do with their own files are not recorded.
  </p>
  <div class="flex flex-wrap items-end gap-3">
    <div class="flex flex-col gap-1.5">
      <label class="text-small font-[650]" for="activity-person">Person</label>
      <select id="activity-person" class={SELECT} bind:value={person} onchange={load}>
        <option value="">Everyone</option>
        {#each people as user (user.id)}
          <option value={user.id}>{userName(user)}</option>
        {/each}
      </select>
    </div>
    <div class="flex flex-col gap-1.5">
      <label class="text-small font-[650]" for="activity-kind">Kind</label>
      <select id="activity-kind" class={SELECT} bind:value={kind} onchange={load}>
        <option value="">Everything</option>
        {#each KINDS as name (name)}
          <option value={name}>{KIND_LABELS[name]}</option>
        {/each}
      </select>
    </div>
    <Field label="From" type="date" bind:value={from} onchange={load} />
    <Field label="To" type="date" bind:value={to} onchange={load} />
    {#if filtered}
      <Button variant="ghost" onclick={clear}>Clear filters</Button>
    {/if}
  </div>

  {#if error}
    <SectionError what="The activity could not be loaded." {error} onretry={load} />
  {:else if items === null}
    <div
      class="flex flex-col gap-3 rounded-card border border-line bg-raised p-4"
      aria-busy="true"
      aria-label="Loading activity"
    >
      {#each [1, 2, 3] as row (row)}
        <Skeleton class="h-8 w-full" />
      {/each}
    </div>
  {:else if items.length === 0}
    <div class="rounded-card border border-line bg-raised">
      <EmptyState title={filtered ? 'Nothing matches these filters' : 'No activity yet'}>
        {filtered
          ? 'Try another person, kind or date.'
          : 'Sign-ins, shares and administration show here.'}
      </EmptyState>
    </div>
  {:else}
    <ul
      class="divide-y divide-line rounded-card border border-line bg-raised"
      aria-label="Activity, newest first"
    >
      {#each items as item (item.id)}
        <li class="flex flex-col gap-0.5 px-4 py-3 sm:flex-row sm:gap-4">
          <time class="shrink-0 text-small text-ink-2 tabular-nums sm:w-44" datetime={item.at}
            >{formatDateTime(item.at)}</time
          >
          <span class="min-w-0 text-row break-words">{sentence(item)}</span>
        </li>
      {/each}
    </ul>
    {#if moreError}
      <SectionError what="More activity could not be loaded." error={moreError} />
    {/if}
    {#if next !== null}
      <div><Button loading={loadingMore} onclick={more}>Show more</Button></div>
    {/if}
  {/if}
</div>
