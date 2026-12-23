<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type ApiError, type StorageMachine } from '$lib/api';
  import { formatBytes, formatDateTime } from '$lib/format';
  import { Banner, Button, EmptyState, Skeleton } from '$lib/ui';
  import SectionError from '../account/SectionError.svelte';
  import RemoveMachine from '../lending/RemoveMachine.svelte';
  import { LentMachines, copiesText, spaceText, stateText } from '../lending/lentMachines.svelte';
  import { UserList, type AdminUser } from './UserList.svelte';
  import { userName } from './view';

  let mayLend = $state<string[]>([]);
  let stoppedAt = $state<string | null>(null);
  let pool = $state({ added_bytes: 0, moved_files: 0, moved_bytes: 0 });
  const machines = new LentMachines('all', async () => {
    const result = await api.getAdminStorageMachines();
    if (!result.ok) return result;
    mayLend = result.value.may_lend;
    stoppedAt = result.value.erasing_stopped_at;
    pool = result.value;
    return { ok: true, value: result.value.items };
  });
  const users = new UserList();

  let removing = $state<StorageMachine | null>(null);
  let busy = $state(false);
  let refusal = $state<ApiError | null>(null);

  const people = $derived((users.items ?? []).filter((user) => user.state !== 'deleting'));

  function owner(id: string): string {
    const user = users.items?.find((item) => item.id === id);
    return user ? userName(user) : id;
  }

  async function allow(user: AdminUser, allowed: boolean) {
    busy = true;
    refusal = null;
    const result = await api.putAdminStorageLending(user.id, allowed);
    busy = false;
    if (!result.ok) refusal = result.error;
    else if (allowed) mayLend = [...mayLend, user.id];
    else mayLend = mayLend.filter((id) => id !== user.id);
  }

  async function release() {
    busy = true;
    refusal = null;
    const result = await api.postAdminStorageEraseRelease();
    busy = false;
    if (result.ok) stoppedAt = null;
    else refusal = result.error;
  }

  onMount(() => {
    void users.load();
    return machines.open();
  });
</script>

<div
  id="lent-computers-panel"
  role="tabpanel"
  aria-labelledby="lent-computers-tab"
  class="flex flex-col gap-5"
>
  {#if stoppedAt}
    <Banner variant="warning">
      <strong class="font-bold">Many files were deleted within one day.</strong>
      Since {formatDateTime(stoppedAt)} the copies of deleted files are kept on the lent computers. If
      the files were meant to go, let their copies be erased when their 30 days are over.
      {#snippet action()}
        <Button size="sm" loading={busy} onclick={release}>They were meant to go</Button>
      {/snippet}
    </Banner>
  {/if}
  {#if refusal}
    <SectionError what="The server refused this change." error={refusal} />
  {/if}
  {#if machines.error}
    <SectionError
      what="The lent computers could not be loaded."
      error={machines.error}
      onretry={() => machines.load()}
    />
  {/if}

  {#if machines.items === null}
    {#if !machines.error}
      <div aria-busy="true" aria-label="Loading lent computers">
        <Skeleton class="h-10 w-full" />
      </div>
    {/if}
  {:else if machines.items.length === 0}
    <div class="rounded-card border border-line bg-raised">
      <EmptyState title="No lent computers yet">
        People who may lend add their computer on their Account page. It keeps encrypted second
        copies and cannot read them.
      </EmptyState>
    </div>
  {:else}
    <p class="text-row">
      {#if pool.added_bytes > 0}
        Lent computers add <strong class="font-bold">{formatBytes(pool.added_bytes)}</strong> to the shared
        space.
      {:else}
        Lent computers add no space yet: that takes computers of two people that have been on for a
        day.
      {/if}
      {#if pool.moved_files > 0}
        {pool.moved_files === 1 ? '1 file' : `${pool.moved_files} files`} ({formatBytes(
          pool.moved_bytes,
        )}) lie only on them, and a backup of the server does not hold these.
      {/if}
    </p>
    <div class="overflow-x-auto rounded-card border border-line bg-raised">
      <table class="w-full text-left text-row" aria-label="Lent computers">
        <thead class="text-small text-ink-2">
          <tr>
            <th scope="col" class="px-4 py-2 font-[650]">Computer</th>
            <th scope="col" class="px-4 py-2 font-[650]">State</th>
            <th scope="col" class="px-4 py-2 font-[650]">Space used</th>
            <th scope="col" class="px-4 py-2 font-[650]">Copies</th>
            <th scope="col" class="hidden px-4 py-2 font-[650] sm:table-cell">Last contact</th>
            <th scope="col" class="px-4 py-2"><span class="sr-only">Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {#each machines.items as machine (machine.id)}
            <tr class="border-t border-line align-top">
              <td class="px-4 py-3">
                {machine.name}
                <span class="block text-small break-all text-ink-2"
                  >{owner(machine.account_id)}</span
                >
              </td>
              <td class="px-4 py-3 text-small">{stateText(machine)}</td>
              <td class="px-4 py-3 text-small tabular-nums">{spaceText(machine)}</td>
              <td class="px-4 py-3 text-small tabular-nums">{copiesText(machine)}</td>
              <td class="hidden px-4 py-3 text-small tabular-nums sm:table-cell">
                {formatDateTime(machine.last_contact_at) || 'Never'}
              </td>
              <td class="px-4 py-3 text-right">
                {#if machine.state !== 'removed'}
                  <Button
                    size="sm"
                    variant="danger-ghost"
                    aria-label="Remove {machine.name}"
                    onclick={() => (removing = machine)}>Remove</Button
                  >
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}

  <section class="flex flex-col gap-2" aria-labelledby="may-lend-h">
    <h2 id="may-lend-h" class="text-h3">Who may lend a computer</h2>
    <p class="text-small text-ink-2">
      Taking this away stops a person adding more computers. The ones they lend already stay.
    </p>
    {#if users.error}
      <SectionError
        what="The users could not be loaded."
        error={users.error}
        onretry={() => users.load()}
      />
    {:else}
      <ul class="divide-y divide-line rounded-card border border-line bg-raised">
        {#each people as user (user.id)}
          {@const allowed = mayLend.includes(user.id)}
          <li class="flex items-center justify-between gap-3 px-4 py-2">
            <span class="min-w-0 text-row break-all">{userName(user)}</span>
            <Button
              size="sm"
              variant="ghost"
              disabled={busy || machines.items === null}
              aria-label="{allowed ? 'Stop' : 'Allow'} {userName(user)} lending"
              onclick={() => allow(user, !allowed)}>{allowed ? 'Stop' : 'Allow'}</Button
            >
          </li>
        {/each}
      </ul>
      {#if users.hasMore}
        <div>
          <Button loading={users.loadingMore} onclick={() => users.more()}>Show more users</Button>
        </div>
      {/if}
    {/if}
  </section>
</div>

{#if removing}
  <RemoveMachine
    machine={removing}
    remove={api.deleteAdminStorageMachine}
    onclose={() => (removing = null)}
    onremoved={() => machines.refresh()}
  />
{/if}
