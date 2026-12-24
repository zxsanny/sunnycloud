<script lang="ts">
  import { onMount } from 'svelte';
  import type { ApiError, FileVersion, NodeView } from '$lib/api';
  import { folderStore, foldVersions, versionContentUrl, VersionHistory } from '$lib/files';
  import { formatBytes, formatDate, formatDateTime } from '$lib/format';
  import { session } from '$lib/session';
  import { receivedShares } from '$lib/shares';
  import { Banner, Button, Modal, Skeleton } from '$lib/ui';

  interface Props {
    node: NodeView;
    /** The share that gives access to the file; null for the person's own. */
    shareId: string | null;
    onrestored?: () => void;
    onclose: () => void;
  }

  let { node, shareId, onrestored, onclose }: Props = $props();

  // The dialog is about the file it was opened for.
  // svelte-ignore state_referenced_locally
  const history = new VersionHistory(node.node_id, shareId);
  const sittings = $derived(foldVersions(history.earlier));
  /** The sittings that show each of their saves, by the id of the newest one. */
  let opened = $state<Record<string, boolean>>({});
  let busy = $state<string | null>(null);
  let outcome = $state<{ ok: boolean; text: string } | null>(null);

  onMount(() => void history.load());

  function authorOf(version: FileVersion): string {
    if (version.author === null) {
      return shareId === null ? 'You' : (receivedShares.find(shareId)?.owner_name ?? 'The owner');
    }
    return version.author.account_id === session.account?.id ? 'You' : version.author.name;
  }

  const REFUSALS: Record<string, string> = {
    file_in_use:
      'The file is open for editing. Close it everywhere and try again, or download this version.',
    quota_exceeded: 'Not enough free storage to restore this version.',
    not_found: 'This version is no longer kept.',
    forbidden: 'You can only view this file.',
  };
  const refusal = (error: ApiError) =>
    REFUSALS[error.code] ?? 'The version could not be restored. Try again.';

  async function restore(version: FileVersion) {
    busy = version.revision_id;
    outcome = null;
    const result = await history.restore(version.revision_id);
    busy = null;
    if (!result.ok) {
      outcome = { ok: false, text: refusal(result.error) };
      return;
    }
    outcome = {
      ok: true,
      text: `The version of ${formatDateTime(version.created_at)} is back. What it replaced is in the list below.`,
    };
    if (onrestored) onrestored();
    else void folderStore.reload();
  }

  async function more() {
    busy = 'more';
    if (!(await history.more())) {
      outcome = { ok: false, text: 'The older versions could not be loaded. Try again.' };
    }
    busy = null;
  }
</script>

{#snippet row(version: FileVersion, hidden: number)}
  {@const when = formatDateTime(version.created_at)}
  <div class="flex flex-wrap items-center gap-x-3 gap-y-1 px-4 py-3">
    <div class="min-w-0 flex-1 basis-full sm:basis-0">
      <p class="text-row">{when}</p>
      <p class="text-small text-ink-2">
        {version.through_upload_link ? 'Received through an upload link' : authorOf(version)} · {formatBytes(
          version.size,
        )}
        {#if version.kept_until}· kept until {formatDate(version.kept_until)}{/if}
      </p>
      {#if hidden > 0}
        <button
          type="button"
          class="text-left text-small text-link underline"
          aria-expanded={opened[version.revision_id] === true}
          onclick={() => (opened[version.revision_id] = !opened[version.revision_id])}
        >
          {hidden} more {hidden === 1 ? 'save' : 'saves'} within 10 minutes
        </button>
      {/if}
    </div>
    <a
      class="-ml-3 rounded-control px-3 py-1.5 text-small font-semibold text-link hover:bg-hover sm:ml-0"
      href={versionContentUrl(node.node_id, version.revision_id, shareId)}
      download={node.name}
      aria-label="Download the version of {when}">Download</a
    >
    {#if version.kept_until}
      <Button
        size="sm"
        loading={busy === version.revision_id}
        disabled={busy !== null}
        aria-label="Restore the version of {when}"
        onclick={() => restore(version)}>Restore</Button
      >
    {/if}
  </div>
{/snippet}

<Modal title="Versions of {node.name}" closeLabel="Close version history" {onclose}>
  {#if outcome}
    <Banner variant={outcome.ok ? 'success' : 'danger'}>{outcome.text}</Banner>
  {/if}
  {#if history.status === 'failed'}
    <Banner variant="danger">
      <strong class="font-bold">The versions could not be loaded.</strong>
      {#snippet action()}
        <Button size="sm" onclick={() => history.load()}>Retry</Button>
      {/snippet}
    </Banner>
  {:else if history.current === null}
    <div aria-busy="true" aria-label="Loading the versions"><Skeleton class="h-12 w-full" /></div>
  {:else}
    <section class="flex flex-col gap-2" aria-labelledby="current-version">
      <h3 id="current-version" class="text-h3">Current version</h3>
      <div class="rounded-card border border-line">{@render row(history.current, 0)}</div>
    </section>
    <section class="flex flex-col gap-2" aria-labelledby="earlier-versions">
      <h3 id="earlier-versions" class="text-h3">Earlier versions</h3>
      {#if sittings.length === 0}
        <p class="text-small text-ink-2">
          None yet. When the file changes, what it was before is kept here for a time.
        </p>
      {:else}
        <ul class="divide-y divide-line rounded-card border border-line">
          {#each sittings as sitting (sitting[0].revision_id)}
            <li>
              {@render row(sitting[0], sitting.length - 1)}
              {#if opened[sitting[0].revision_id]}
                <ul class="border-t border-line pl-6">
                  {#each sitting.slice(1) as version (version.revision_id)}
                    <li>{@render row(version, 0)}</li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
      {#if history.next !== null}
        <div>
          <Button size="sm" loading={busy === 'more'} disabled={busy !== null} onclick={more}
            >Show older</Button
          >
        </div>
      {/if}
      <p class="text-small text-ink-2">Earlier versions use none of your storage.</p>
    </section>
  {/if}
</Modal>
