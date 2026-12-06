<script lang="ts">
  import { untrack } from 'svelte';
  import { api, type ApiError, type DataServerKeyGate } from '$lib/api';
  import { Banner, Button, Field, Modal } from '$lib/ui';
  import SectionError from '../account/SectionError.svelte';
  import { highestConfirmedKey, missingNames, parseKeyId, type DataServer } from './dataServers';

  let { servers }: { servers: DataServer[] } = $props();

  let keyText = $state('');
  let keyError = $state<string | undefined>(undefined);
  let gate = $state<DataServerKeyGate | null>(null);
  let checking = $state(false);
  let gateError = $state<ApiError | null>(null);
  let confirming = $state(false);
  let overriding = $state(false);
  let overrideError = $state<ApiError | null>(null);
  /** Only the newest read may set the view: an older answer arriving late is dropped. */
  let latest = 0;

  const names = $derived(gate ? missingNames(gate, servers) : []);
  const waiting = $derived(gate !== null && gate.missing.length > 0);

  async function read() {
    keyError = undefined;
    gateError = null;
    const parsed = parseKeyId(keyText);
    if (!parsed.ok) {
      gate = null;
      if (keyText.trim() !== '') keyError = 'Enter a whole number, such as 3.';
      return;
    }
    const mine = ++latest;
    checking = true;
    const result = await api.getAdminDataServerGate(parsed.key);
    if (mine !== latest) return;
    checking = false;
    if (result.ok) gate = result.value;
    else {
      gate = null;
      gateError = result.error;
    }
  }

  // Reads when the tab opens and again after the admin's own action changed the list; no timer.
  $effect(() => {
    const list = servers;
    untrack(() => {
      const known = highestConfirmedKey(list);
      if (keyText === '' && known !== null) keyText = String(known);
      void read();
    });
  });

  async function override() {
    const parsed = parseKeyId(keyText);
    if (!parsed.ok) return;
    overriding = true;
    overrideError = null;
    const result = await api.putAdminDataServerGateOverride(parsed.key);
    overriding = false;
    confirming = false;
    if (result.ok) {
      latest++;
      gate = result.value;
    } else overrideError = result.error;
  }
</script>

<section
  class="flex flex-col gap-3 rounded-card border border-line bg-raised p-5"
  aria-labelledby="gate-h"
>
  <h2 id="gate-h" class="text-h3">Master key</h2>
  <p class="text-small text-ink-2">
    A new master key becomes the current one when every active data server has confirmed it. Pick a
    key to see who is still missing.
  </p>
  <form
    class="flex flex-col gap-3 sm:flex-row sm:items-start"
    onsubmit={(event) => {
      event.preventDefault();
      void read();
    }}
  >
    <div class="sm:w-56">
      <Field
        label="Master key id"
        bind:value={keyText}
        inputmode="numeric"
        autocomplete="off"
        error={keyError}
      />
    </div>
    <div class="sm:pt-[26px]">
      <Button type="submit" loading={checking}>Check key</Button>
    </div>
  </form>

  {#if gateError}
    <SectionError what="The key gate could not be read." error={gateError} onretry={read} />
  {/if}
  {#if overrideError}
    <SectionError what="The key was not overridden." error={overrideError} />
  {/if}

  {#if gate}
    {#if waiting && gate.overridden}
      <Banner variant="warning">
        <strong class="font-bold">Key {gate.key_id} was overridden.</strong>
        Not confirmed by {names.join(', ')}. Those data servers count new files as "waiting for
        key".
      </Banner>
    {:else if waiting}
      <Banner variant="warning">
        <strong class="font-bold">Key {gate.key_id} is waiting for data servers.</strong>
        Not confirmed yet by: {names.join(', ')}.
        {#snippet action()}
          <Button size="sm" variant="danger-ghost" onclick={() => (confirming = true)}>
            Override…
          </Button>
        {/snippet}
      </Banner>
    {:else}
      <Banner variant="success">
        <strong class="font-bold">Key {gate.key_id} is confirmed.</strong>
        Every active data server has confirmed it.
      </Banner>
    {/if}
  {/if}
</section>

{#if confirming && gate}
  {#snippet footer()}
    <Button variant="ghost" disabled={overriding} onclick={() => (confirming = false)}
      >Cancel</Button
    >
    <Button variant="danger" loading={overriding} onclick={override}>
      Override for key {gate?.key_id}
    </Button>
  {/snippet}
  <Modal
    title="Override the wait for key {gate.key_id}?"
    closeLabel="Close override warning"
    onclose={() => (confirming = false)}
    {footer}
  >
    <p class="text-row">
      These data servers have not confirmed key {gate.key_id}:
      <strong class="font-semibold">{names.join(', ')}</strong>.
    </p>
    <p class="text-row">
      If you override, the key can become current anyway, and those data servers will count new
      files as "waiting for key" until they confirm it.
    </p>
  </Modal>
{/if}
