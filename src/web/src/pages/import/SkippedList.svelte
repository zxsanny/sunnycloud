<script lang="ts">
  import type { RunView } from './view';

  let { run }: { run: RunView } = $props();

  const COUNT = new Intl.NumberFormat('en-GB');
  /** The frame and the REST run name the first 100; the rest are counted. */
  const more = $derived(Math.max(0, run.skipped - run.firstSkipped.length));
</script>

<section
  class="flex flex-col gap-3 rounded-card border border-line bg-raised p-5"
  aria-labelledby="drive-skipped-h"
>
  <h2 id="drive-skipped-h" class="text-h3">Skipped ({COUNT.format(run.skipped)})</h2>
  <p class="text-small text-ink-2">These files were not copied. Each line says why.</p>
  <ul class="flex flex-col gap-2" aria-label="Skipped files">
    {#each run.firstSkipped as file, at (at)}
      <li class="flex flex-col">
        <span class="font-code text-small break-all">{file.path}</span>
        <span class="text-small text-ink-2">{file.reason}</span>
      </li>
    {/each}
  </ul>
  {#if more > 0}
    <p class="text-small text-ink-2">and {COUNT.format(more)} more</p>
  {/if}
</section>
