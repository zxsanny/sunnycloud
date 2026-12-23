<script lang="ts">
  import { formatBytes } from '$lib/format';
  import { Banner, Button } from '$lib/ui';
  import { limitAt, limitScale, positionOf } from './view';

  interface Props {
    name: string;
    limit: number | null;
    /** The size of the server's disk, the end of the slider. */
    disk: number;
    saving: boolean;
    failure: string | null;
    onsave: (limit: number | null) => void;
  }
  let { name, limit, disk, saving, failure, onsave }: Props = $props();

  const scale = $derived(limitScale(disk));
  /** Follows the stored limit until it is dragged, and again after a save. */
  let position = $derived(positionOf(scale, limit));
  const chosen = $derived(limitAt(scale, position));
  const text = $derived(chosen === null ? 'No limit' : formatBytes(chosen));

  function save(event: SubmitEvent) {
    event.preventDefault();
    onsave(chosen);
  }
</script>

<form class="flex flex-col gap-3" onsubmit={save} aria-label="Limit of {name}">
  <div class="flex items-center gap-4">
    <input
      type="range"
      class="h-6 min-w-0 flex-1 cursor-pointer accent-action disabled:cursor-not-allowed"
      min="1"
      max={scale.positions}
      step="1"
      bind:value={position}
      disabled={saving}
      aria-label="Limit of {name}"
      aria-valuetext={text}
    />
    <output class="w-20 flex-none text-right text-row font-[650] tabular-nums">{text}</output>
  </div>
  <div class="flex flex-wrap items-center justify-between gap-3">
    <p class="text-small text-ink-2 tabular-nums">
      Disk {formatBytes(disk)}. All the way right: no limit.
    </p>
    <Button
      type="submit"
      variant="primary"
      loading={saving}
      disabled={chosen === limit}
      disabledReason="Move the slider to change the limit.">Save limit</Button
    >
  </div>
  {#if failure}
    <Banner variant="danger">{failure}</Banner>
  {/if}
</form>
