<script lang="ts">
  // The v1.2 vault pages (E-26/n01): the list at /vaults, a new vault at /vaults/new and one vault at /vaults/{id}. Only
  // a build with WEB_VAULT_PAGE=1 resolves these routes to this file (vite.config.ts); v1.0 and v1.1 release builds
  // never contain it. Keep `data-vault-page` on the root element: the build-output check (tests/vault.test.ts) finds
  // vault code by it.
  import { onMount, untrack } from 'svelte';
  import { vaultHref } from '$lib/files';
  import { navigate, route } from '$lib/router';
  import { Banner, Button, Skeleton } from '$lib/ui';
  import { vault } from '$lib/vault';
  import { realtime } from '../app/realtime';
  import AppShell from './AppShell.svelte';
  import CreateVault from './vault/CreateVault.svelte';
  import OpenVault from './vault/OpenVault.svelte';
  import RecoveryKey from './vault/RecoveryKey.svelte';
  import ReplacedVault from './vault/ReplacedVault.svelte';
  import TrashedVault from './vault/TrashedVault.svelte';
  import UnlockVault from './vault/UnlockVault.svelte';
  import VaultJobs from './vault/VaultJobs.svelte';
  import VaultsList from './vault/VaultsList.svelte';

  // One of the person's own vaults, or (at /shared/:share/vault) one that somebody shares with them. Another vault, or
  // the list, locks this one.
  const shareId = $derived(route.params.share ?? null);
  const address = $derived(route.params.vault ?? null);
  const creating = $derived(route.path === '/vaults/new');
  const listed = $derived(shareId === null && address === null && !creating);

  const load = () => vault.load(address, shareId);

  $effect(() => {
    const [share, own, fresh] = [shareId, address, creating];
    untrack(() => {
      // The page of a vault that was just made, or the full address of one that is shown already.
      if (own !== null && share === null && (own === vault.vaultId || own === vault.rootId)) return;
      vault.close();
      if (fresh) void vault.startCreate();
      else if (own !== null || share !== null) void vault.load(own, share);
      // The address before there were several vaults.
      else if (route.path !== '/vaults') navigate('/vaults', { replace: true });
    });
  });

  // A vault has its own id for an address: after it was made, and for a link that named its folder.
  $effect(() => {
    const [id, root, own, fresh] = [vault.vaultId, vault.rootId, address, creating];
    if (id === null || vault.shareId !== null) return;
    if (fresh || (own !== id && own === root))
      untrack(() => navigate(vaultHref(id), { replace: true }));
  });

  onMount(() => {
    realtime.start();
    // A page in the back-forward cache keeps its Worker, so leaving in any way locks the vault.
    const lock = () => vault.lock();
    addEventListener('pagehide', lock);
    return () => {
      removeEventListener('pagehide', lock);
      realtime.stop();
      vault.close();
    };
  });
</script>

<svelte:window
  onbeforeunload={(event) => {
    if (vault.zip.active) event.preventDefault();
  }}
/>

<AppShell>
  <div data-vault-page class="flex flex-1 flex-col px-4 py-6 lg:px-8">
    {#if vault.keyNotSaved !== null && vault.phase !== 'recovery'}
      <Banner variant="warning">
        <strong class="font-bold"
          >The new recovery key of “{vault.keyNotSaved}” was not saved.</strong
        >
        Open that vault with its passphrase and choose “Make a new recovery key”.
        {#snippet action()}<Button size="sm" onclick={() => (vault.keyNotSaved = null)}
            >Close</Button
          >{/snippet}
      </Banner>
    {/if}
    {#if listed}
      <VaultsList />
    {:else if vault.phase === 'loading'}
      <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading the vault">
        <Skeleton class="h-10 w-64" />
        <Skeleton class="h-10 w-full" />
      </div>
    {:else if vault.phase === 'failed'}
      <Banner variant="danger">
        <strong class="font-bold">The vault could not be loaded.</strong>
        {#snippet action()}<Button
            size="sm"
            onclick={() => void (creating ? vault.startCreate() : load())}>Retry</Button
          >{/snippet}
      </Banner>
    {:else if vault.phase === 'missing'}
      <Banner variant="warning">
        <strong class="font-bold">You have no vault at this address.</strong>
        {#snippet action()}<Button size="sm" onclick={() => navigate('/vaults')}>Your vaults</Button
          >{/snippet}
      </Banner>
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
        {#snippet action()}<Button size="sm" onclick={() => navigate('/vaults')}>Your vaults</Button
          >{/snippet}
      </Banner>
    {:else}
      <OpenVault />
    {/if}
  </div>
  {#snippet panel()}
    {#if !listed && vault.phase === 'open'}<VaultJobs />{/if}
  {/snippet}
</AppShell>
