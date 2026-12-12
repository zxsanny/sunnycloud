<script lang="ts">
  import { api } from '$lib/api';
  import { BrandMark, Button, EmptyState, Skeleton } from '$lib/ui';

  // third-party-licences.txt, written by scripts/notices.mjs into every build (owner decision D36). Public: no session.
  let text = $state<string | null>(null);
  let failed = $state(false);

  async function load() {
    failed = false;
    text = null;
    const result = await api.getThirdPartyLicences();
    if (result.ok) text = result.value;
    else failed = true;
  }

  void load();
</script>

<main class="flex min-h-screen flex-col items-center bg-surface px-4 py-10 md:px-6">
  <div class="flex w-full max-w-4xl flex-col gap-6">
    <BrandMark />
    <div class="flex flex-col gap-1">
      <h1 class="text-h1">Open-source licences</h1>
      <p class="text-small text-ink-2">
        The open-source software this web app is built with, and the licence of each part.
        <a class="text-link underline" href="/">Back to your files</a>
      </p>
    </div>
    {#if failed}
      <EmptyState title="The licence list could not be loaded">
        Check your connection and try again.
        {#snippet action()}
          <Button size="sm" onclick={load}>Try again</Button>
        {/snippet}
      </EmptyState>
    {:else if text === null}
      <Skeleton class="h-96 w-full" />
    {:else}
      <pre
        class="overflow-x-auto rounded-card border border-line bg-sunken p-4 font-code text-small whitespace-pre-wrap">{text}</pre>
    {/if}
  </div>
</main>
