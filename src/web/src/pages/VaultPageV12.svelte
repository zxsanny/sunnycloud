<script lang="ts">
  // The v1.2 vault page (E-26/n01). Only a build with WEB_VAULT_PAGE=1 resolves the /vault route to this file
  // (vite.config.ts); v1.0 and v1.1 release builds never contain it. Keep `data-vault-page` on the root element: the
  // build-output check (tests/vault.test.ts) finds vault code by it.
  import { onMount, untrack } from 'svelte';
  import { navigate, route } from '$lib/router';
  import { Banner, Button, Skeleton } from '$lib/ui';
  import { vault } from '$lib/vault';
  import { realtime } from '../app/realtime';
  import AppShell from './AppShell.svelte';
  import CreateVault from './vault/CreateVault.svelte';
  import NoVault from './vault/NoVault.svelte';
  import OpenVault from './vault/OpenVault.svelte';
  import RecoveryKey from './vault/RecoveryKey.svelte';
  import ReplacedVault from './vault/ReplacedVault.svelte';
  import TrashedVault from './vault/TrashedVault.svelte';
  import UnlockVault from './vault/UnlockVault.svelte';

  // The person's own vault, or (at /shared/:share/vault) one that somebody shares with them. Another vault locks this one.
  const shareId = $derived(route.params.share ?? null);
  $effect(() => {
    const id = shareId;
    untrack(() => {
      vault.lock();
      void vault.load(id);
    });
  });

  onMount(() => {
    realtime.start();
    // A page in the back-forward cache keeps its Worker, so leaving in any way locks the vault.
    const lock = () => vault.lock();
    addEventListener('pagehide', lock);
    return () => {
      removeEventListener('pagehide', lock);
      realtime.stop();
      lock();
    };
  });
</script>

<AppShell>
  <div data-vault-page class="flex flex-1 flex-col px-4 py-6 lg:px-8">
    {#if vault.phase === 'loading'}
      <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading the vault">
        <Skeleton class="h-10 w-64" />
        <Skeleton class="h-10 w-full" />
      </div>
    {:else if vault.phase === 'failed'}
      <Banner variant="danger">
        <strong class="font-bold">The vault could not be loaded.</strong>
        {#snippet action()}<Button size="sm" onclick={() => vault.load(shareId)}>Retry</Button
          >{/snippet}
      </Banner>
    {:else if vault.phase === 'none'}
      <NoVault />
    {:else if vault.phase === 'create'}
      <CreateVault />
    {:else if vault.phase === 'recovery'}
      <RecoveryKey />
    {:else if vault.phase === 'locked'}
      <UnlockVault />
    {:else if vault.phase === 'replaced'}
      <ReplacedVault />
    {:else if vault.phase === 'trashed'}
      <TrashedVault />
    {:else if vault.phase === 'ended'}
      <Banner variant="warning">
        <strong class="font-bold">This vault is not shared with you any more.</strong>
        {#snippet action()}<Button size="sm" onclick={() => navigate('/shared')}
            >Shared with me</Button
          >{/snippet}
      </Banner>
    {:else}
      <OpenVault />
    {/if}
  </div>
</AppShell>
