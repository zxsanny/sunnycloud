<script lang="ts">
  import Info from '@lucide/svelte/icons/info';
  import { onMount } from 'svelte';
  import { api, type NodeView } from '$lib/api';
  import { OwnerShares } from '$lib/shares';
  import { Banner, Button, Modal, Skeleton } from '$lib/ui';
  import CreatedPanel from './share/CreatedPanel.svelte';
  import LinkList from './share/LinkList.svelte';
  import NewLinkForm from './share/NewLinkForm.svelte';

  let { node, onclose }: { node: NodeView; onclose: () => void } = $props();

  // svelte-ignore state_referenced_locally
  const shares = new OwnerShares(api, node.node_id, globalThis.location.origin);

  onMount(() => {
    void shares.load();
    void shares.loadLimits();
  });
</script>

{#snippet done()}
  <Button onclick={onclose}>Done</Button>
{/snippet}

<Modal
  title="Share {node.name}"
  width={560}
  closeLabel="Close share dialog"
  {onclose}
  footer={shares.created ? done : undefined}
>
  {#if shares.created}
    <CreatedPanel created={shares.created} />
  {:else}
    <NewLinkForm {shares} oncancel={onclose} />
    <hr class="border-line" />
  {/if}
  <section class="flex flex-col gap-3" aria-labelledby="links-h">
    <h3 id="links-h" class="text-h3">Links for this file</h3>
    {#if shares.status === 'loading'}
      <Skeleton class="h-16 w-full" />
    {:else if shares.status === 'failed'}
      <Banner variant="danger">
        The links could not be loaded.
        {#snippet action()}
          <Button size="sm" onclick={() => void shares.load()}>Try again</Button>
        {/snippet}
      </Banner>
    {:else}
      <LinkList {shares} />
    {/if}
    <p class="flex items-start gap-2 text-small text-ink-2">
      <Info class="mt-0.5 size-4 flex-none" aria-hidden="true" />Links follow the file: they keep
      working after you rename or move it. Deleting the file ends its links.
    </p>
  </section>
</Modal>
