<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type ApiError, type StorageMachine } from '$lib/api';
  import { formatDateTime } from '$lib/format';
  import { Button, CopyButton, Field, Skeleton } from '$lib/ui';
  import RemoveMachine from '../lending/RemoveMachine.svelte';
  import {
    LentMachines,
    copiesText,
    joinCommand,
    spaceText,
    stateText,
  } from '../lending/lentMachines.svelte';
  import SectionError from './SectionError.svelte';
  import { errorText } from './view';

  let mayLend = $state(false);
  const machines = new LentMachines('own', async () => {
    const result = await api.getStorageMachines();
    if (!result.ok) return result;
    mayLend = result.value.may_lend;
    return { ok: true, value: result.value.items };
  });

  let name = $state('');
  let adding = $state(false);
  let addError = $state<ApiError | null>(null);
  /** The join code exists only in the add answer: kept in memory until the panel is closed or the page is left. */
  let created = $state<{ name: string; code: string; expires: string } | null>(null);
  let removing = $state<StorageMachine | null>(null);

  const command = joinCommand(window.location.origin);

  async function add(event: SubmitEvent) {
    event.preventDefault();
    adding = true;
    addError = null;
    created = null;
    const forName = name.trim();
    const result = await api.postStorageMachine(forName);
    adding = false;
    if (!result.ok) {
      addError = result.error;
      return;
    }
    name = '';
    created = {
      name: forName,
      code: result.value.join_code,
      expires: result.value.join_code_expires_at,
    };
    await machines.refresh();
  }

  function refusal(error: ApiError): string {
    return error.code === 'invalid_name'
      ? 'Give the computer a name of 1 to 100 characters.'
      : errorText(error);
  }

  onMount(() => machines.open());
</script>

<section
  class="flex flex-col gap-4 rounded-card bg-raised p-5 shadow-card"
  aria-labelledby="lend-h"
>
  <div>
    <h2 id="lend-h" class="text-h2">Storage you lend</h2>
    <p class="text-small text-ink-2">
      A computer of yours that stays on can keep encrypted second copies of the files on this
      server. Nobody can read them there, you included.
    </p>
  </div>

  {#if machines.error}
    <SectionError
      what="Your computers could not be loaded."
      error={machines.error}
      onretry={() => machines.load()}
    />
  {/if}
  {#if machines.items === null}
    {#if !machines.error}
      <div aria-busy="true" aria-label="Loading your computers">
        <Skeleton class="h-10 w-full" />
      </div>
    {/if}
  {:else}
    {#if machines.items.length > 0}
      <ul class="flex flex-col divide-y divide-line" aria-label="Computers you lend">
        {#each machines.items as machine (machine.id)}
          <li class="flex flex-wrap items-start justify-between gap-3 py-3">
            <div class="min-w-0">
              <p class="text-row font-semibold break-words">{machine.name}</p>
              <p class="text-small">{stateText(machine)}</p>
              {#if machine.state !== 'waiting_for_join'}
                <p class="text-small text-ink-2 tabular-nums">
                  {spaceText(machine)} · copies: {copiesText(machine)} · last contact {formatDateTime(
                    machine.last_contact_at,
                  ) || 'never'}
                </p>
              {/if}
            </div>
            {#if machine.state !== 'removed'}
              <Button
                size="sm"
                variant="danger-ghost"
                aria-label="Remove {machine.name}"
                onclick={() => (removing = machine)}>Remove</Button
              >
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
    {#if mayLend}
      <form class="flex flex-col gap-3 sm:flex-row sm:items-start" onsubmit={add}>
        <div class="flex-1">
          <Field
            label="Computer name"
            placeholder="For example: Living room NAS"
            bind:value={name}
            autocomplete="off"
            helper="You get a join code for it. It needs Linux and Docker."
            error={addError ? refusal(addError) : undefined}
          />
        </div>
        <div class="sm:pt-[26px]">
          <Button type="submit" loading={adding}>Add computer</Button>
        </div>
      </form>
    {:else}
      <p class="text-small text-ink-2">To add a computer, ask your administrator to allow it.</p>
    {/if}
  {/if}

  {#if created}
    <div class="flex flex-col gap-3 rounded-card bg-sun-fill p-4 text-sun-on">
      <h3 class="text-h3">Join code for {created.name}</h3>
      <p
        class="rounded-control border border-line bg-raised p-3 font-code text-small break-all text-ink"
        data-testid="lend-join-code"
      >
        {created.code}
      </p>
      <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
        <CopyButton text={created.code} label="Copy join code" />
        <p class="text-small font-semibold">
          Shown only now. Works once, until {formatDateTime(created.expires)}.
        </p>
        <Button size="sm" variant="ghost" onclick={() => (created = null)}>Close</Button>
      </div>
      <p class="text-small">
        On the computer, unpack the setup file your administrator gave you and run this in its
        folder. Change the folder and the space to lend; it then asks for the code.
      </p>
      <p
        class="rounded-control border border-line bg-raised p-3 font-code text-small break-all text-ink"
        data-testid="lend-command"
      >
        {command}
      </p>
      <div><CopyButton text={command} label="Copy command" /></div>
    </div>
  {/if}
</section>

{#if removing}
  <RemoveMachine
    machine={removing}
    remove={api.deleteStorageMachine}
    onclose={() => (removing = null)}
    onremoved={() => machines.refresh()}
  />
{/if}
