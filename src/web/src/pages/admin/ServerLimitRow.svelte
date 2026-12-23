<script lang="ts">
  import { api } from '$lib/api';
  import { formatBytes } from '$lib/format';
  import { Button, Field } from '$lib/ui';
  import { errorText } from '../account/view';
  import LimitSlider from './LimitSlider.svelte';
  import { limitBytes, type QuotaUnit } from './view';

  interface Props {
    server: string;
    name: string;
    detail: string;
    limit: number | null;
    /** The size of the server's disk, the scale of the slider; null when it is not known, then the limit is typed. */
    disk: number | null;
    onsaved: (limit: number | null) => void;
  }
  let { server, name, detail, limit, disk, onsaved }: Props = $props();

  let size = $state('');
  let unit = $state<QuotaUnit>('GB');
  let saving = $state(false);
  let failure = $state<string | null>(null);

  async function put(bytes: number | null) {
    failure = null;
    saving = true;
    const result = await api.putAdminSpaceLimit(server, bytes);
    saving = false;
    if (result.ok) {
      size = '';
      onsaved(bytes);
    } else {
      failure = errorText(result.error);
    }
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    const parsed = limitBytes(size, unit);
    if (parsed.ok) void put(parsed.bytes);
    else failure = parsed.reason;
  }
</script>

<li
  class="grid gap-4 p-5 {disk === null
    ? 'md:grid-cols-[minmax(0,1fr)_auto]'
    : 'md:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]'} md:items-start"
  data-testid="server-limit"
>
  <div class="flex flex-col gap-1">
    <span class="text-row font-[650]">{name}</span>
    <span class="text-small tabular-nums">
      {limit === null ? 'No limit' : `Limit ${formatBytes(limit)}`}
    </span>
    {#if detail !== ''}<span class="text-small text-ink-2 tabular-nums">{detail}</span>{/if}
  </div>
  {#if disk !== null}
    <LimitSlider {name} {limit} {disk} {saving} {failure} onsave={put} />
  {:else}
    <form class="flex flex-wrap items-start gap-2" onsubmit={save} aria-label="Limit of {name}">
      <div class="w-36">
        <Field
          label="New limit"
          inputmode="decimal"
          bind:value={size}
          error={failure ?? undefined}
        />
      </div>
      <div class="flex flex-col gap-1.5">
        <label class="text-small font-[650]" for="limit-unit-{server}">Unit</label>
        <select
          id="limit-unit-{server}"
          class="h-10 rounded-control border border-line-strong bg-raised px-3 text-ink"
          bind:value={unit}
        >
          <option>GB</option>
          <option>TB</option>
        </select>
      </div>
      <div class="flex gap-2 pt-[26px]">
        <Button type="submit" variant="primary" loading={saving}>Save limit</Button>
        {#if limit !== null}
          <Button
            variant="ghost"
            disabled={saving}
            aria-label="Remove the limit of {name}"
            onclick={() => put(null)}>Remove</Button
          >
        {/if}
      </div>
    </form>
  {/if}
</li>
