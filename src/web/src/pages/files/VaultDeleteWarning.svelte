<script lang="ts">
  import { Button } from '$lib/ui';

  /**
   * The second step before the vault's folder is deleted from the Files page (drawing approved 2026-12-18): the
   * person ticks that they understand, then deletes. The vault waits in the Trash and can be restored from there.
   */
  let { busy, ondelete, oncancel }: { busy: boolean; ondelete: () => void; oncancel: () => void } =
    $props();

  let understood = $state(false);
</script>

<div class="flex flex-col gap-2 px-3 py-2" role="group" aria-label="Confirm deleting your vault">
  <strong class="text-row font-bold text-ink">Delete your vault?</strong>
  <span class="text-small text-ink-2">
    Everything in it goes to the Trash. You can restore the vault from there until it is removed for
    good; after that its files are gone.
  </span>
  <label class="flex items-start gap-2 text-small text-ink">
    <input type="checkbox" class="mt-0.5" bind:checked={understood} />
    I understand that everything in the vault goes with it.
  </label>
  <div class="flex gap-2">
    <Button variant="ghost" size="sm" disabled={busy} onclick={oncancel}>Keep vault</Button>
    <Button variant="danger" size="sm" loading={busy} disabled={!understood} onclick={ondelete}
      >Delete vault</Button
    >
  </div>
</div>
