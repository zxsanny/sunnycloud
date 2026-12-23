<script lang="ts">
  import AlertTriangle from '@lucide/svelte/icons/alert-triangle';
  import Lock from '@lucide/svelte/icons/lock';
  import Plus from '@lucide/svelte/icons/plus';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import { onMount } from 'svelte';
  import { api, type NodeView } from '$lib/api';
  import { sharedVaultHref, vaultHref } from '$lib/files';
  import { navigate } from '$lib/router';
  import { ACCESS_TEXT } from '$lib/shares';
  import { Banner, Button, EmptyState, Skeleton } from '$lib/ui';
  import { VaultList } from '$lib/vault';
  import ShareDialog from '../files/ShareDialog.svelte';

  const list = new VaultList(api);
  let sharing = $state<NodeView | null>(null);

  const CARD = 'divide-y divide-line overflow-hidden rounded-card border border-line bg-raised';

  onMount(() => void list.load());
</script>

{#snippet row(href: string, name: string, line: string)}
  <Lock class="size-5 flex-none text-action" aria-hidden="true" />
  <div class="min-w-0 flex-1">
    <a class="block truncate text-row font-medium text-ink hover:underline" {href} title={name}
      >{name}</a
    >
    {#if line}<span class="block truncate text-small text-ink-2">{line}</span>{/if}
  </div>
{/snippet}

<div class="flex flex-col gap-6">
  <div class="flex flex-wrap items-start gap-3">
    <div class="min-w-0 flex-1 basis-72">
      <h1 class="text-h1">Vaults</h1>
      <p class="text-small text-ink-2">
        Files in a vault are encrypted in this browser before they are sent. The server cannot read
        their content or their names, and neither can the person who runs it.
      </p>
    </div>
    <Button variant="primary" onclick={() => navigate('/vaults/new')}>
      <Plus class="size-5" aria-hidden="true" />New vault
    </Button>
  </div>

  {#if list.status === 'failed'}
    <Banner variant="danger">
      <strong class="font-bold">The vaults could not be loaded.</strong>
      {#snippet action()}<Button size="sm" onclick={() => void list.load()}>Retry</Button>{/snippet}
    </Banner>
  {:else if list.status === 'loading'}
    <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading the vaults">
      <Skeleton class="h-14 w-full" />
      <Skeleton class="h-14 w-full" />
    </div>
  {:else}
    <section class="flex flex-col gap-3" aria-labelledby="own-vaults-h">
      <h2 id="own-vaults-h" class="text-h3">Your vaults</h2>
      {#if list.own.length === 0}
        <div class="rounded-card border border-line bg-raised">
          <EmptyState title="Keep some files to yourself">
            Make a vault for private papers, and another one to share with the people you choose.
            Each has its own passphrase.
          </EmptyState>
        </div>
      {:else}
        <ul class={CARD} aria-labelledby="own-vaults-h">
          {#each list.own as { id, folder, trashed } (id)}
            <li class="flex items-center gap-3 px-4 py-3">
              {@render row(vaultHref(id), folder.name, trashed ? 'In the Trash' : '')}
              {#if !trashed}
                <Button
                  size="sm"
                  aria-label="Share {folder.name}"
                  onclick={() => (sharing = folder)}
                >
                  <UserPlus class="size-4" aria-hidden="true" />Share
                </Button>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    {#if list.shared.length > 0}
      <section class="flex flex-col gap-3" aria-labelledby="shared-vaults-h">
        <h2 id="shared-vaults-h" class="text-h3">Shared with you</h2>
        <ul class={CARD} aria-labelledby="shared-vaults-h">
          {#each list.shared as share (share.share_id)}
            <li class="flex items-center gap-3 px-4 py-3">
              {@render row(
                sharedVaultHref(share.share_id),
                share.item.name,
                `${share.owner_name} · ${ACCESS_TEXT[share.role]}`,
              )}
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <p class="flex items-start gap-2 text-small text-ink-2">
      <AlertTriangle class="mt-0.5 size-4 flex-none" aria-hidden="true" />
      Nobody can reset a vault. If you lose both its passphrase and its recovery key, its files are gone.
    </p>
  {/if}
</div>

{#if sharing}
  <ShareDialog nodes={[sharing]} onclose={() => (sharing = null)} />
{/if}
