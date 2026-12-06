<script lang="ts">
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import { api, type ApiError } from '$lib/api';
  import { Button, CopyButton, Field } from '$lib/ui';
  import { errorText } from '../account/view';
  import { formatWhen } from './dataServers';

  let { onadded }: { onadded: () => Promise<void> } = $props();

  let name = $state('');
  let adding = $state(false);
  let addError = $state<ApiError | null>(null);
  /** The join code exists only in the add answer: it lives here, in memory, until the panel is closed or the view is left. Never stored, logged or put in a URL. */
  let created = $state<{ name: string; code: string; expires: string } | null>(null);

  function refusal(error: ApiError): string {
    return error.code === 'invalid_name'
      ? 'Give the data server a name of 1 to 100 characters.'
      : errorText(error);
  }

  async function add(event: SubmitEvent) {
    event.preventDefault();
    adding = true;
    addError = null;
    created = null;
    const forName = name.trim();
    const result = await api.postAdminDataServer(forName);
    if (!result.ok) {
      adding = false;
      addError = result.error;
      return;
    }
    name = '';
    created = {
      name: forName,
      code: result.value.join_code,
      expires: result.value.join_code_expires_at,
    };
    await onadded();
    adding = false;
  }
</script>

<form
  class="flex flex-col gap-3 rounded-card border border-line bg-raised p-5 lg:flex-row lg:items-start"
  onsubmit={add}
>
  <div class="flex-1">
    <Field
      label="Data server name"
      placeholder="For example: Garage disk"
      bind:value={name}
      autocomplete="off"
      helper="Only admins see the name. Adding a data server gives you a join code for its setup."
      error={addError ? refusal(addError) : undefined}
    />
  </div>
  <div class="lg:pt-[26px]">
    <Button type="submit" variant="primary" loading={adding}>Add data server</Button>
  </div>
</form>

{#if created}
  <section
    class="flex flex-col gap-3 rounded-card bg-sun-fill p-4 text-sun-on"
    aria-labelledby="join-code-h"
  >
    <h2 id="join-code-h" class="flex items-center gap-2 text-h3">
      <CircleCheck class="size-5" aria-hidden="true" />
      Data server {created.name} added
    </h2>
    <p
      class="rounded-control border border-line bg-raised p-3 font-code text-small break-all text-ink"
      data-testid="join-code"
    >
      {created.code}
    </p>
    <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
      <CopyButton text={created.code} label="Copy join code" />
      <p class="text-small font-semibold">
        This is the only time the join code is shown. Give this to the new server's setup.
      </p>
      <Button size="sm" variant="ghost" onclick={() => (created = null)}>Close</Button>
    </div>
    <p class="text-small tabular-nums">Single use · expires {formatWhen(created.expires)}</p>
  </section>
{/if}
