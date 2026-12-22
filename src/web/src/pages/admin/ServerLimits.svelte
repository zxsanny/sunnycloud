<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type ApiError } from '$lib/api';
  import { formatBytes } from '$lib/format';
  import { Skeleton } from '$lib/ui';
  import { storageRefresh } from '../shell/storage';
  import SectionError from '../account/SectionError.svelte';
  import ServerLimitRow from './ServerLimitRow.svelte';

  interface Props {
    /** Bytes free for everyone without an own quota; null with an installation default. */
    sharedFree: number | null;
    /** After a saved limit: the free space people share has changed. */
    onchanged: () => void;
  }
  let { sharedFree, onchanged }: Props = $props();

  const refreshMeter = storageRefresh();

  interface Row {
    server: string;
    name: string;
    detail: string;
    limit: number | null;
    /** The size of its disk; null when the server does not report it. */
    disk: number | null;
  }
  let rows = $state<Row[] | null>(null);
  let error = $state<ApiError | null>(null);

  async function load() {
    error = null;
    const [limits, servers] = await Promise.all([
      api.getAdminSpaceLimits(),
      api.getAdminDataServers(),
    ]);
    if (!limits.ok) error = limits.error;
    else if (!servers.ok) error = servers.error;
    else {
      const limit = (server: string) =>
        limits.value.items.find((item) => item.server === server)?.limit ?? null;
      rows = [
        {
          server: 'main',
          name: 'This server',
          detail: '',
          limit: limit('main'),
          disk: limits.value.main_disk_bytes,
        },
        ...servers.value.items
          .filter((item) => item.state !== 'revoked')
          .map((item) => ({
            server: item.id,
            name: item.name,
            detail: 'Data server, keeps copies',
            limit: limit(item.id),
            disk: null,
          })),
      ];
    }
  }

  function saved(server: string, limit: number | null) {
    rows = rows?.map((row) => (row.server === server ? { ...row, limit } : row)) ?? null;
    onchanged();
    refreshMeter();
  }

  onMount(() => void load());
</script>

<section class="flex flex-col gap-3" aria-labelledby="server-limits-h">
  <h2 id="server-limits-h" class="text-h3">Server limits</h2>
  <p class="text-small text-ink-2">
    The most sunnycloud may use on each server, for everyone together. Without a limit it may use
    all free space of the disk.
  </p>
  {#if error}
    <SectionError what="The server limits could not be loaded." {error} onretry={load} />
  {:else if rows === null}
    <div
      class="rounded-card border border-line bg-raised p-4"
      aria-busy="true"
      aria-label="Loading server limits"
    >
      <Skeleton class="h-10 w-full" />
    </div>
  {:else}
    <ul class="divide-y divide-line rounded-card border border-line bg-raised">
      {#each rows as row (row.server)}
        <ServerLimitRow
          server={row.server}
          name={row.name}
          detail={row.server === 'main' && sharedFree !== null
            ? `${formatBytes(sharedFree)} free for everyone`
            : row.detail}
          limit={row.limit}
          disk={row.disk}
          onsaved={(limit) => saved(row.server, limit)}
        />
      {/each}
    </ul>
  {/if}
</section>
