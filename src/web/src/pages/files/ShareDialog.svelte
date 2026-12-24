<script lang="ts">
  import Info from '@lucide/svelte/icons/info';
  import { onMount } from 'svelte';
  import { api, type NodeView } from '$lib/api';
  import { vaultHref } from '$lib/files';
  import { navigate } from '$lib/router';
  import { ItemPeople, OwnerShares } from '$lib/shares';
  import { Banner, Button, Modal, Skeleton } from '$lib/ui';
  import CreatedPanel from './share/CreatedPanel.svelte';
  import LinkList from './share/LinkList.svelte';
  import NewLinkForm from './share/NewLinkForm.svelte';
  import PeopleSection from './share/PeopleSection.svelte';

  /** One item with its people and links, or several that are shared with people in one step. */
  let { nodes, onclose }: { nodes: NodeView[]; onclose: () => void } = $props();

  const node = $derived(nodes[0] as NodeView);
  const several = $derived(nodes.length > 1);
  const folder = $derived(node.kind === 'folder');
  const linkable = $derived(!several && node.vault !== true);

  // svelte-ignore state_referenced_locally
  const shares = new OwnerShares(api, node.node_id, globalThis.location.origin);
  // svelte-ignore state_referenced_locally
  const people = new ItemPeople(api, nodes);

  function toVault() {
    onclose();
    navigate(vaultHref(node.node_id));
  }

  onMount(() => {
    if (!linkable) return;
    void shares.load();
    void shares.loadLimits();
  });
</script>

{#snippet done()}
  <Button onclick={onclose}>Done</Button>
{/snippet}

<Modal
  title={several ? `Share ${nodes.length} items` : `Share ${node.name}`}
  width={560}
  closeLabel="Close share dialog"
  {onclose}
  footer={shares.created || !linkable ? done : undefined}
>
  {#if shares.created}
    <CreatedPanel created={shares.created} />
  {:else}
    <PeopleSection
      {people}
      kind={several ? 'several' : node.kind}
      vault={node.vault === true}
      onvault={toVault}
    />
    <hr class="border-line" />
  {/if}
  {#if several}
    <p class="text-small text-ink-2">Links are made for one file or folder at a time.</p>
  {:else if linkable}
    {@render links()}
  {:else}
    <p class="text-small text-ink-2">
      A vault has no links: only people you add can open it, and files from a visitor would arrive
      unencrypted.
    </p>
  {/if}
</Modal>

{#snippet links()}
  {#if !shares.created}
    <NewLinkForm {shares} {folder} oncancel={onclose} />
    <hr class="border-line" />
  {/if}
  <section class="flex flex-col gap-3" aria-labelledby="links-h">
    <h3 id="links-h" class="text-h3">Links for this {folder ? 'folder' : 'file'}</h3>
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
      <LinkList {shares} {folder} />
    {/if}
    <p class="flex items-start gap-2 text-small text-ink-2">
      <Info class="mt-0.5 size-4 flex-none" aria-hidden="true" />Links follow the
      {folder ? 'folder' : 'file'}: they keep working after you rename or move it. Deleting it ends
      its links.
    </p>
  </section>
{/snippet}
