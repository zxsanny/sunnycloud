<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type ApiError } from '$lib/api';
  import { Banner, Button, EmptyState, Modal, Skeleton } from '$lib/ui';
  import SectionError from '../account/SectionError.svelte';
  import AddDataServer from './AddDataServer.svelte';
  import DataServerGate from './DataServerGate.svelte';
  import {
    STATE_TEXT,
    canRevoke,
    canRotate,
    confirmedKeysText,
    formatWhen,
    type DataServer,
  } from './dataServers';

  let servers = $state<DataServer[] | null>(null);
  let loadError = $state<ApiError | null>(null);
  /** The row waiting for the admin's confirmation, and what the confirmation is for. */
  let asking = $state<{ server: DataServer; action: 'revoke' | 'rotate' } | null>(null);
  let acting = $state(false);
  let actionError = $state<ApiError | null>(null);
  let rotated = $state<string | null>(null);

  // Live state and last contact need a data server frame on the realtime channel; the server has none
  // yet, so this list is read when the tab opens and after the admin's own action. Live push is a later
  // task: do not stand in for it with a timer.
  async function load() {
    loadError = null;
    const result = await api.getAdminDataServers();
    if (result.ok) servers = result.value.items;
    else loadError = result.error;
  }

  async function confirm() {
    if (asking === null) return;
    const { server, action } = asking;
    acting = true;
    actionError = null;
    rotated = null;
    const result =
      action === 'revoke'
        ? await api.deleteAdminDataServer(server.id)
        : await api.postAdminDataServerTokenRotation(server.id);
    acting = false;
    asking = null;
    if (!result.ok) {
      actionError = result.error;
      return;
    }
    if (action === 'rotate') rotated = server.name;
    await load();
  }

  onMount(() => void load());
</script>

<div
  id="data-servers-panel"
  role="tabpanel"
  aria-labelledby="data-servers-tab"
  class="flex flex-col gap-5"
>
  <AddDataServer onadded={load} />

  {#if rotated}
    <Banner variant="success">
      <strong class="font-bold">Token rotated.</strong>
      {rotated} receives a new token the next time it connects.
    </Banner>
  {/if}
  {#if actionError}
    <SectionError what="The data server was not changed." error={actionError} />
  {/if}

  {#if loadError}
    <SectionError what="The data servers could not be loaded." error={loadError} onretry={load} />
  {/if}
  {#if servers === null}
    {#if !loadError}
      <div
        class="flex flex-col gap-3 rounded-card border border-line bg-raised p-4"
        aria-busy="true"
        aria-label="Loading data servers"
      >
        {#each [1, 2] as row (row)}
          <Skeleton class="h-10 w-full" />
        {/each}
      </div>
    {/if}
  {:else if servers.length === 0}
    <div class="rounded-card border border-line bg-raised">
      <EmptyState title="No data servers yet">
        A data server keeps a second copy of your files on another machine. Add one above to get its
        join code.
      </EmptyState>
    </div>
  {:else}
    <div class="overflow-x-auto rounded-card border border-line bg-raised">
      <table class="w-full text-left text-row" aria-label="Data servers">
        <thead class="text-small text-ink-2">
          <tr>
            <th scope="col" class="px-4 py-2 font-[650]">Data server</th>
            <th scope="col" class="px-4 py-2 font-[650]">State</th>
            <th scope="col" class="hidden px-4 py-2 font-[650] sm:table-cell">Last contact</th>
            <th scope="col" class="hidden px-4 py-2 font-[650] sm:table-cell">
              Master keys confirmed
            </th>
            <th scope="col" class="px-4 py-2"><span class="sr-only">Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {#each servers as server (server.id)}
            <tr class="border-t border-line align-top">
              <td class="px-4 py-3">{server.name}</td>
              <td class="px-4 py-3 text-small">
                <span class="font-semibold">{STATE_TEXT[server.state]}</span>
                {#if server.needs_new_enrolment}
                  <span class="block text-ink-2">Must enrol again</span>
                {/if}
              </td>
              <td class="hidden px-4 py-3 text-small tabular-nums sm:table-cell">
                {formatWhen(server.last_contact_at)}
              </td>
              <td class="hidden px-4 py-3 text-small tabular-nums sm:table-cell">
                {confirmedKeysText(server)}
              </td>
              <td class="px-4 py-3 text-right">
                <div class="flex flex-wrap justify-end gap-2">
                  {#if canRotate(server)}
                    <Button
                      size="sm"
                      aria-label="Rotate token of {server.name}"
                      onclick={() => (asking = { server, action: 'rotate' })}>Rotate token</Button
                    >
                  {/if}
                  {#if canRevoke(server)}
                    <Button
                      size="sm"
                      variant="danger-ghost"
                      aria-label="Revoke {server.name}"
                      onclick={() => (asking = { server, action: 'revoke' })}>Revoke</Button
                    >
                  {/if}
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <DataServerGate {servers} />
  {/if}
</div>

{#if asking}
  {#snippet footer()}
    <Button variant="ghost" disabled={acting} onclick={() => (asking = null)}>Cancel</Button>
    <Button
      variant={asking?.action === 'revoke' ? 'danger' : 'primary'}
      loading={acting}
      onclick={confirm}
    >
      {asking?.action === 'revoke' ? 'Revoke data server' : 'Rotate token'}
    </Button>
  {/snippet}
  <Modal
    title={asking.action === 'revoke'
      ? `Revoke ${asking.server.name}?`
      : `Rotate the token of ${asking.server.name}?`}
    closeLabel="Close confirmation"
    onclose={() => (asking = null)}
    {footer}
  >
    {#if asking.action === 'revoke'}
      <p class="text-row">
        Its access and its database copying stop within seconds. Add a new data server if you need
        one in its place.
      </p>
    {:else}
      <p class="text-row">
        {asking.server.name} receives a new token the next time it connects. Nothing changes until then.
      </p>
    {/if}
  </Modal>
{/if}
